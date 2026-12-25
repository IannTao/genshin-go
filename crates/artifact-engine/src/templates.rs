//! Built-in lightweight build templates with catalog-validated keys.
//!
//! The registry stays small and maintainable: it covers common main DPS, sub
//! DPS, support, healer, and shielder characters and every returned
//! [`BuildTarget`] is validated against the loaded [`ArtifactCatalog`].
//! Characters without a curated entry fall back to an element/role template.
//! Callers can freely clone and edit any returned target; nothing in the engine
//! treats template defaults as immutable or locks a user override out.

use std::collections::BTreeMap;

use genshin_data::{
    entities::Element,
    keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey},
};

use crate::{
    builds::{
        ArtifactCatalog, BuildRole, BuildTarget, MAX_WEIGHT, MainStatWeight, SetConstraint,
        is_substat_key,
    },
    error::EngineError,
};

type MainStatSpec = (&'static str, &'static str, u8);
type SubstatSpec = (&'static str, u8);

enum TemplateSet {
    FourPiece(&'static str),
    TwoPlusTwo(&'static str, &'static str),
}

struct TemplateEntry {
    character: &'static str,
    role: BuildRole,
    set: TemplateSet,
    main: &'static [MainStatSpec],
    substats: &'static [SubstatSpec],
    crit_rate_cap: Option<f64>,
    energy_recharge_min: Option<f64>,
}

/// Curated defaults kept small and readable; every key is checked against the
/// loaded `encyclopedia-v3` catalog before a target is returned.
const BUILTIN_TEMPLATES: &[TemplateEntry] = &[
    TemplateEntry {
        character: "HuTao",
        role: BuildRole::MainDps,
        set: TemplateSet::FourPiece("CrimsonWitchOfFlames"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "hp_", 100),
            ("sands", "eleMas", 85),
            ("sands", "atk_", 70),
            ("goblet", "pyro_dmg_", 100),
            ("circlet", "critRate_", 100),
            ("circlet", "critDMG_", 100),
        ],
        substats: &[
            ("critRate_", 100),
            ("critDMG_", 100),
            ("hp_", 75),
            ("eleMas", 65),
            ("atk_", 35),
            ("enerRech_", 15),
        ],
        crit_rate_cap: Some(100.0),
        energy_recharge_min: None,
    },
    TemplateEntry {
        character: "RaidenShogun",
        role: BuildRole::MainDps,
        set: TemplateSet::FourPiece("EmblemOfSeveredFate"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "enerRech_", 100),
            ("sands", "atk_", 85),
            ("goblet", "electro_dmg_", 100),
            ("goblet", "atk_", 60),
            ("circlet", "critRate_", 100),
            ("circlet", "critDMG_", 100),
        ],
        substats: &[
            ("critRate_", 100),
            ("critDMG_", 100),
            ("enerRech_", 65),
            ("atk_", 60),
        ],
        crit_rate_cap: Some(100.0),
        energy_recharge_min: Some(70.0),
    },
    TemplateEntry {
        character: "Neuvillette",
        role: BuildRole::MainDps,
        set: TemplateSet::FourPiece("MarechausseeHunter"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "hp_", 100),
            ("goblet", "hydro_dmg_", 100),
            ("circlet", "critRate_", 100),
            ("circlet", "critDMG_", 100),
        ],
        substats: &[
            ("critRate_", 100),
            ("critDMG_", 100),
            ("hp_", 80),
            ("enerRech_", 20),
        ],
        crit_rate_cap: Some(100.0),
        energy_recharge_min: None,
    },
    TemplateEntry {
        character: "Arlecchino",
        role: BuildRole::MainDps,
        set: TemplateSet::FourPiece("FragmentOfHarmonicWhimsy"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "atk_", 100),
            ("goblet", "pyro_dmg_", 100),
            ("circlet", "critRate_", 100),
            ("circlet", "critDMG_", 100),
        ],
        substats: &[
            ("critRate_", 100),
            ("critDMG_", 100),
            ("atk_", 60),
            ("enerRech_", 15),
        ],
        crit_rate_cap: Some(100.0),
        energy_recharge_min: None,
    },
    TemplateEntry {
        character: "Xingqiu",
        role: BuildRole::SubDps,
        set: TemplateSet::FourPiece("EmblemOfSeveredFate"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "enerRech_", 100),
            ("sands", "atk_", 80),
            ("goblet", "hydro_dmg_", 100),
            ("circlet", "critRate_", 100),
            ("circlet", "critDMG_", 100),
        ],
        substats: &[
            ("critRate_", 100),
            ("critDMG_", 100),
            ("enerRech_", 50),
            ("atk_", 40),
        ],
        crit_rate_cap: Some(100.0),
        energy_recharge_min: None,
    },
    TemplateEntry {
        character: "Yelan",
        role: BuildRole::SubDps,
        set: TemplateSet::FourPiece("EmblemOfSeveredFate"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "hp_", 100),
            ("sands", "enerRech_", 90),
            ("goblet", "hydro_dmg_", 100),
            ("circlet", "critRate_", 100),
            ("circlet", "critDMG_", 100),
        ],
        substats: &[
            ("critRate_", 100),
            ("critDMG_", 100),
            ("hp_", 70),
            ("enerRech_", 35),
        ],
        crit_rate_cap: Some(100.0),
        energy_recharge_min: None,
    },
    TemplateEntry {
        character: "Nahida",
        role: BuildRole::SubDps,
        set: TemplateSet::FourPiece("DeepwoodMemories"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "eleMas", 100),
            ("goblet", "eleMas", 100),
            ("goblet", "dendro_dmg_", 85),
            ("circlet", "eleMas", 100),
            ("circlet", "critRate_", 80),
            ("circlet", "critDMG_", 80),
        ],
        substats: &[
            ("eleMas", 100),
            ("critRate_", 85),
            ("critDMG_", 85),
            ("enerRech_", 25),
        ],
        crit_rate_cap: Some(100.0),
        energy_recharge_min: None,
    },
    TemplateEntry {
        character: "KaedeharaKazuha",
        role: BuildRole::Support,
        set: TemplateSet::FourPiece("ViridescentVenerer"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "eleMas", 100),
            ("goblet", "eleMas", 100),
            ("circlet", "eleMas", 100),
        ],
        substats: &[
            ("eleMas", 100),
            ("enerRech_", 65),
            ("critRate_", 25),
            ("critDMG_", 25),
            ("atk_", 15),
        ],
        crit_rate_cap: None,
        energy_recharge_min: None,
    },
    TemplateEntry {
        character: "Bennett",
        role: BuildRole::Support,
        set: TemplateSet::FourPiece("NoblesseOblige"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "enerRech_", 100),
            ("sands", "hp_", 90),
            ("goblet", "hp_", 100),
            ("goblet", "pyro_dmg_", 70),
            ("circlet", "heal_", 90),
            ("circlet", "critRate_", 70),
            ("circlet", "critDMG_", 70),
        ],
        substats: &[
            ("enerRech_", 70),
            ("hp_", 80),
            ("critRate_", 40),
            ("critDMG_", 40),
            ("atk_", 30),
        ],
        crit_rate_cap: Some(100.0),
        energy_recharge_min: Some(50.0),
    },
    TemplateEntry {
        character: "Furina",
        role: BuildRole::Support,
        set: TemplateSet::FourPiece("GoldenTroupe"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "hp_", 100),
            ("sands", "enerRech_", 90),
            ("goblet", "hp_", 100),
            ("goblet", "hydro_dmg_", 85),
            ("circlet", "critRate_", 100),
            ("circlet", "critDMG_", 100),
            ("circlet", "hp_", 85),
        ],
        substats: &[
            ("critRate_", 100),
            ("critDMG_", 100),
            ("hp_", 80),
            ("enerRech_", 35),
        ],
        crit_rate_cap: Some(100.0),
        energy_recharge_min: Some(60.0),
    },
    TemplateEntry {
        character: "SangonomiyaKokomi",
        role: BuildRole::Healer,
        set: TemplateSet::FourPiece("OceanHuedClam"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "hp_", 100),
            ("sands", "enerRech_", 90),
            ("goblet", "hydro_dmg_", 80),
            ("goblet", "hp_", 100),
            ("circlet", "heal_", 100),
            ("circlet", "hp_", 90),
        ],
        substats: &[
            ("hp_", 100),
            ("enerRech_", 70),
            ("atk_", 30),
            ("eleMas", 20),
        ],
        crit_rate_cap: None,
        energy_recharge_min: Some(50.0),
    },
    TemplateEntry {
        character: "Nilou",
        role: BuildRole::SubDps,
        set: TemplateSet::TwoPlusTwo("TenacityOfTheMillelith", "VourukashasGlow"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "hp_", 100),
            ("goblet", "hp_", 100),
            ("circlet", "hp_", 100),
        ],
        substats: &[
            ("hp_", 100),
            ("enerRech_", 60),
            ("eleMas", 40),
            ("critRate_", 20),
            ("critDMG_", 20),
        ],
        crit_rate_cap: None,
        energy_recharge_min: None,
    },
    TemplateEntry {
        character: "Zhongli",
        role: BuildRole::Shielder,
        set: TemplateSet::FourPiece("TenacityOfTheMillelith"),
        main: &[
            ("flower", "hp", 100),
            ("plume", "atk", 100),
            ("sands", "hp_", 100),
            ("goblet", "hp_", 100),
            ("goblet", "geo_dmg_", 70),
            ("circlet", "hp_", 100),
            ("circlet", "critRate_", 70),
            ("circlet", "critDMG_", 70),
        ],
        substats: &[
            ("hp_", 100),
            ("atk_", 30),
            ("enerRech_", 40),
            ("critRate_", 30),
            ("critDMG_", 30),
        ],
        crit_rate_cap: None,
        energy_recharge_min: None,
    },
];

/// Returns every built-in template target after validating it against `catalog`.
pub fn builtin_templates<C: ArtifactCatalog>(catalog: &C) -> Result<Vec<BuildTarget>, EngineError> {
    let mut targets = Vec::with_capacity(BUILTIN_TEMPLATES.len());
    for entry in BUILTIN_TEMPLATES {
        let target = entry_target(entry)?;
        target.validate_against(catalog)?;
        targets.push(target);
    }
    Ok(targets)
}

/// Returns default targets for one character, falling back by element and role.
///
/// Curated registry entries win when present. A known catalog character without
/// a curated entry uses its catalog element; an entirely unknown character key
/// still receives a valid role-based fallback target.
pub fn default_targets_for<C: ArtifactCatalog>(
    catalog: &C,
    character_key: &CharacterKey,
    role: Option<BuildRole>,
) -> Result<Vec<BuildTarget>, EngineError> {
    let matching: Vec<&TemplateEntry> = BUILTIN_TEMPLATES
        .iter()
        .filter(|entry| entry.character == character_key.as_str())
        .filter(|entry| role.is_none_or(|wanted| entry.role == wanted))
        .collect();
    if !matching.is_empty() {
        let mut targets = Vec::with_capacity(matching.len());
        for entry in matching {
            let target = entry_target(entry)?;
            target.validate_against(catalog)?;
            targets.push(target);
        }
        return Ok(targets);
    }
    let chosen_role = role.unwrap_or(BuildRole::MainDps);
    let element = catalog.character_element(character_key);
    Ok(vec![fallback_target(character_key, element, chosen_role)?])
}

/// Builds a role/element fallback target that accepts any set combination.
pub fn fallback_target(
    character_key: &CharacterKey,
    element: Option<Element>,
    role: BuildRole,
) -> Result<BuildTarget, EngineError> {
    let target = BuildTarget {
        target_id: format!("fallback:{}:{}", character_key.as_str(), role.as_key()),
        character_key: character_key.clone(),
        purpose: role.as_key().to_owned(),
        set_constraint: SetConstraint::Any,
        main_stat_weights: fallback_main_stats(element, role),
        substat_weights: fallback_substats(role),
        crit_rate_cap: match role {
            BuildRole::MainDps | BuildRole::SubDps | BuildRole::Support => Some(100.0),
            BuildRole::Healer | BuildRole::Shielder => None,
        },
        energy_recharge_min: None,
        priority: role.default_priority(),
        enabled: true,
    };
    target
        .validate()
        .map_err(|error| EngineError::InvalidTemplate {
            key: target.target_id.clone(),
            reason: error.to_string(),
        })?;
    Ok(target)
}

/// Maps a character element to its matching goblet damage-bonus stat.
pub const fn element_damage_stat(element: Element) -> StatKey {
    match element {
        Element::Anemo => StatKey::AnemoDamageBonus,
        Element::Geo => StatKey::GeoDamageBonus,
        Element::Electro => StatKey::ElectroDamageBonus,
        Element::Hydro => StatKey::HydroDamageBonus,
        Element::Pyro => StatKey::PyroDamageBonus,
        Element::Cryo => StatKey::CryoDamageBonus,
        Element::Dendro => StatKey::DendroDamageBonus,
    }
}

fn entry_target(entry: &TemplateEntry) -> Result<BuildTarget, EngineError> {
    let character_key =
        CharacterKey::from_key(entry.character).map_err(|error| EngineError::InvalidTemplate {
            key: entry.character.to_owned(),
            reason: format!("invalid character key: {error}"),
        })?;
    let set_constraint = match &entry.set {
        TemplateSet::FourPiece(set) => SetConstraint::FourPiece {
            set_key: parse_set_key(entry.character, set)?,
        },
        TemplateSet::TwoPlusTwo(first, second) => SetConstraint::TwoPlusTwo {
            first: parse_set_key(entry.character, first)?,
            second: parse_set_key(entry.character, second)?,
        },
    };
    let mut main_stat_weights = Vec::with_capacity(entry.main.len());
    for &(slot, stat, weight) in entry.main {
        let slot_key = SlotKey::from_key(slot).map_err(|error| EngineError::InvalidTemplate {
            key: entry.character.to_owned(),
            reason: format!("invalid slot key `{slot}`: {error}"),
        })?;
        let stat_key = StatKey::from_key(stat).map_err(|error| EngineError::InvalidTemplate {
            key: entry.character.to_owned(),
            reason: format!("invalid main stat key `{stat}`: {error}"),
        })?;
        if weight > MAX_WEIGHT {
            return Err(EngineError::InvalidTemplate {
                key: entry.character.to_owned(),
                reason: format!("main stat weight {weight} exceeds {MAX_WEIGHT}"),
            });
        }
        main_stat_weights.push(MainStatWeight {
            slot: slot_key,
            stat: stat_key,
            weight,
        });
    }
    let mut substat_weights = BTreeMap::new();
    for &(stat, weight) in entry.substats {
        let stat_key = StatKey::from_key(stat).map_err(|error| EngineError::InvalidTemplate {
            key: entry.character.to_owned(),
            reason: format!("invalid substat key `{stat}`: {error}"),
        })?;
        if !is_substat_key(stat_key) {
            return Err(EngineError::InvalidTemplate {
                key: entry.character.to_owned(),
                reason: format!("`{stat}` is not a valid substat"),
            });
        }
        if weight > MAX_WEIGHT {
            return Err(EngineError::InvalidTemplate {
                key: entry.character.to_owned(),
                reason: format!("substat weight {weight} exceeds {MAX_WEIGHT}"),
            });
        }
        if substat_weights.insert(stat_key, weight).is_some() {
            return Err(EngineError::InvalidTemplate {
                key: entry.character.to_owned(),
                reason: format!("duplicate substat weight `{stat}`"),
            });
        }
    }
    let target = BuildTarget {
        target_id: format!("default:{}:{}", entry.character, entry.role.as_key()),
        character_key,
        purpose: entry.role.as_key().to_owned(),
        set_constraint,
        main_stat_weights,
        substat_weights,
        crit_rate_cap: entry.crit_rate_cap,
        energy_recharge_min: entry.energy_recharge_min,
        priority: entry.role.default_priority(),
        enabled: true,
    };
    target
        .validate()
        .map_err(|error| EngineError::InvalidTemplate {
            key: entry.character.to_owned(),
            reason: error.to_string(),
        })?;
    Ok(target)
}

fn parse_set_key(character: &str, raw: &str) -> Result<ArtifactSetKey, EngineError> {
    ArtifactSetKey::from_key(raw).map_err(|error| EngineError::InvalidTemplate {
        key: character.to_owned(),
        reason: format!("invalid artifact set key `{raw}`: {error}"),
    })
}

fn fallback_main_stats(element: Option<Element>, role: BuildRole) -> Vec<MainStatWeight> {
    let mut weights = vec![
        MainStatWeight {
            slot: SlotKey::Flower,
            stat: StatKey::Hp,
            weight: 100,
        },
        MainStatWeight {
            slot: SlotKey::Plume,
            stat: StatKey::Atk,
            weight: 100,
        },
    ];
    let sands: &[(StatKey, u8)] = match role {
        BuildRole::MainDps | BuildRole::SubDps => {
            &[(StatKey::AtkPercent, 100), (StatKey::ElementalMastery, 70)]
        }
        BuildRole::Support => &[
            (StatKey::EnergyRecharge, 100),
            (StatKey::ElementalMastery, 80),
            (StatKey::AtkPercent, 50),
        ],
        BuildRole::Healer => &[
            (StatKey::HpPercent, 100),
            (StatKey::EnergyRecharge, 80),
            (StatKey::AtkPercent, 60),
        ],
        BuildRole::Shielder => &[(StatKey::HpPercent, 100), (StatKey::DefPercent, 90)],
    };
    append_slot(&mut weights, SlotKey::Sands, sands);

    let goblet: Vec<(StatKey, u8)> = match role {
        BuildRole::MainDps | BuildRole::SubDps => match element {
            Some(element) => vec![
                (element_damage_stat(element), 100),
                (StatKey::ElementalMastery, 60),
            ],
            None => vec![(StatKey::AtkPercent, 100), (StatKey::HpPercent, 70)],
        },
        BuildRole::Support => vec![(StatKey::ElementalMastery, 100), (StatKey::HpPercent, 80)],
        BuildRole::Healer => vec![(StatKey::HpPercent, 100), (StatKey::AtkPercent, 70)],
        BuildRole::Shielder => vec![(StatKey::HpPercent, 100), (StatKey::DefPercent, 80)],
    };
    append_slot(&mut weights, SlotKey::Goblet, &goblet);

    let circlet: &[(StatKey, u8)] = match role {
        BuildRole::MainDps | BuildRole::SubDps => &[
            (StatKey::CritRate, 100),
            (StatKey::CritDamage, 100),
            (StatKey::ElementalMastery, 60),
            (StatKey::AtkPercent, 50),
        ],
        BuildRole::Support => &[
            (StatKey::ElementalMastery, 100),
            (StatKey::HpPercent, 80),
            (StatKey::CritRate, 50),
            (StatKey::CritDamage, 50),
        ],
        BuildRole::Healer => &[
            (StatKey::HealingBonus, 100),
            (StatKey::HpPercent, 90),
            (StatKey::AtkPercent, 70),
        ],
        BuildRole::Shielder => &[
            (StatKey::HpPercent, 100),
            (StatKey::DefPercent, 90),
            (StatKey::CritRate, 40),
            (StatKey::CritDamage, 40),
        ],
    };
    append_slot(&mut weights, SlotKey::Circlet, circlet);
    weights
}

fn append_slot(weights: &mut Vec<MainStatWeight>, slot: SlotKey, specs: &[(StatKey, u8)]) {
    weights.extend(
        specs
            .iter()
            .map(|&(stat, weight)| MainStatWeight { slot, stat, weight }),
    );
}

fn fallback_substats(role: BuildRole) -> BTreeMap<StatKey, u8> {
    let specs: &[(StatKey, u8)] = match role {
        BuildRole::MainDps => &[
            (StatKey::CritRate, 100),
            (StatKey::CritDamage, 100),
            (StatKey::AtkPercent, 60),
            (StatKey::ElementalMastery, 40),
            (StatKey::EnergyRecharge, 20),
        ],
        BuildRole::SubDps => &[
            (StatKey::CritRate, 100),
            (StatKey::CritDamage, 100),
            (StatKey::AtkPercent, 50),
            (StatKey::EnergyRecharge, 40),
            (StatKey::ElementalMastery, 30),
        ],
        BuildRole::Support => &[
            (StatKey::EnergyRecharge, 80),
            (StatKey::ElementalMastery, 70),
            (StatKey::CritRate, 50),
            (StatKey::CritDamage, 50),
            (StatKey::HpPercent, 40),
            (StatKey::AtkPercent, 30),
        ],
        BuildRole::Healer => &[
            (StatKey::HpPercent, 100),
            (StatKey::EnergyRecharge, 60),
            (StatKey::AtkPercent, 50),
            (StatKey::ElementalMastery, 30),
            (StatKey::CritRate, 20),
            (StatKey::CritDamage, 20),
        ],
        BuildRole::Shielder => &[
            (StatKey::HpPercent, 100),
            (StatKey::DefPercent, 70),
            (StatKey::EnergyRecharge, 40),
            (StatKey::CritRate, 30),
            (StatKey::CritDamage, 30),
            (StatKey::AtkPercent, 20),
        ],
    };
    specs.iter().copied().collect()
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture setup and assertions fail fast with their context"
)]
mod tests {
    use super::*;
    use crate::builds::SetEffects;
    use std::collections::BTreeSet;

    #[derive(Clone, Default)]
    struct FakeCatalog {
        characters: BTreeMap<CharacterKey, Option<Element>>,
        sets: BTreeMap<ArtifactSetKey, SetEffects>,
    }

    impl ArtifactCatalog for FakeCatalog {
        fn has_character(&self, key: &CharacterKey) -> bool {
            self.characters.contains_key(key)
        }

        fn character_element(&self, key: &CharacterKey) -> Option<Element> {
            self.characters.get(key).copied().flatten()
        }

        fn set_effects(&self, key: &ArtifactSetKey) -> Option<SetEffects> {
            self.sets.get(key).copied()
        }
    }

    fn registry_catalog() -> FakeCatalog {
        let mut catalog = FakeCatalog::default();
        for entry in BUILTIN_TEMPLATES {
            let character = CharacterKey::from_key(entry.character).expect("character key");
            catalog.characters.entry(character).or_insert(None);
            match &entry.set {
                TemplateSet::FourPiece(set) => {
                    catalog.sets.insert(
                        ArtifactSetKey::from_key(set).expect("set key"),
                        SetEffects {
                            two_piece: true,
                            four_piece: true,
                        },
                    );
                }
                TemplateSet::TwoPlusTwo(first, second) => {
                    for set in [first, second] {
                        catalog.sets.insert(
                            ArtifactSetKey::from_key(set).expect("set key"),
                            SetEffects {
                                two_piece: true,
                                four_piece: true,
                            },
                        );
                    }
                }
            }
        }
        catalog
    }

    #[test]
    fn builtin_templates_validate_against_the_registry_catalog() {
        let catalog = registry_catalog();
        let targets = builtin_templates(&catalog).expect("builtin templates");
        assert_eq!(targets.len(), BUILTIN_TEMPLATES.len());
        assert!(targets.len() >= 10);
        let mut ids = BTreeSet::new();
        let mut roles = BTreeSet::new();
        for target in &targets {
            assert!(ids.insert(target.target_id.clone()));
            roles.insert(target.purpose.clone());
            assert!(target.validate_against(&catalog).is_ok());
        }
        for role in BuildRole::ALL {
            assert!(roles.contains(role.as_key()), "missing role {role:?}");
        }
    }

    #[test]
    fn builtin_templates_report_missing_catalog_entries_and_effects() {
        let mut missing_character = registry_catalog();
        missing_character
            .characters
            .remove(&CharacterKey::from_key("HuTao").expect("character"));
        assert!(matches!(
            builtin_templates(&missing_character),
            Err(EngineError::MissingCharacter(_))
        ));

        let mut missing_set = registry_catalog();
        missing_set
            .sets
            .remove(&ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("set"));
        assert!(matches!(
            builtin_templates(&missing_set),
            Err(EngineError::MissingArtifactSet(_))
        ));

        let mut missing_effect = registry_catalog();
        if let Some(effects) = missing_effect
            .sets
            .get_mut(&ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("set"))
        {
            effects.four_piece = false;
        }
        assert!(matches!(
            builtin_templates(&missing_effect),
            Err(EngineError::MissingSetEffect { pieces: 4, .. })
        ));
    }

    #[test]
    fn curated_character_returns_its_registered_targets() {
        let mut catalog = registry_catalog();
        catalog.characters.insert(
            CharacterKey::from_key("HuTao").expect("character"),
            Some(Element::Pyro),
        );
        let hu_tao = CharacterKey::from_key("HuTao").expect("character");
        let targets = default_targets_for(&catalog, &hu_tao, None).expect("HuTao defaults");
        assert_eq!(targets.len(), 1);
        let target = targets.first().expect("target");
        assert_eq!(target.purpose, "main-dps");
        assert_eq!(
            target.set_constraint,
            SetConstraint::FourPiece {
                set_key: ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("set")
            }
        );
        assert_eq!(target.priority, BuildRole::MainDps.default_priority());
        assert_eq!(
            target.main_stat_weight(SlotKey::Goblet, StatKey::PyroDamageBonus),
            100
        );
    }

    #[test]
    fn unknown_character_falls_back_by_element_and_role() {
        let mut catalog = registry_catalog();
        catalog.characters.insert(
            CharacterKey::from_key("Amber").expect("character"),
            Some(Element::Pyro),
        );
        let amber = CharacterKey::from_key("Amber").expect("character");
        let dps = default_targets_for(&catalog, &amber, None)
            .expect("fallback")
            .into_iter()
            .next()
            .expect("target");
        assert_eq!(dps.set_constraint, SetConstraint::Any);
        assert_eq!(dps.purpose, "main-dps");
        assert_eq!(
            dps.main_stat_weight(SlotKey::Goblet, StatKey::PyroDamageBonus),
            100
        );
        assert_eq!(dps.crit_rate_cap, Some(100.0));

        let unknown = CharacterKey::from_key("FutureCharacter").expect("character");
        let healer = default_targets_for(&catalog, &unknown, Some(BuildRole::Healer))
            .expect("healer fallback")
            .into_iter()
            .next()
            .expect("target");
        assert_eq!(healer.set_constraint, SetConstraint::Any);
        assert_eq!(healer.purpose, "healer");
        assert_eq!(
            healer.main_stat_weight(SlotKey::Circlet, StatKey::HealingBonus),
            100
        );
        assert_eq!(healer.crit_rate_cap, None);

        let default_dps = default_targets_for(&catalog, &unknown, None)
            .expect("default fallback")
            .into_iter()
            .next()
            .expect("target");
        assert_eq!(default_dps.purpose, "main-dps");
        assert_eq!(
            default_dps.main_stat_weight(SlotKey::Goblet, StatKey::AtkPercent),
            100
        );
    }

    #[test]
    fn known_character_with_unmatched_role_uses_element_fallback() {
        let mut catalog = registry_catalog();
        catalog.characters.insert(
            CharacterKey::from_key("KaedeharaKazuha").expect("character"),
            Some(Element::Anemo),
        );
        let kazuha = CharacterKey::from_key("KaedeharaKazuha").expect("character");
        let targets =
            default_targets_for(&catalog, &kazuha, Some(BuildRole::MainDps)).expect("fallback");
        assert_eq!(targets.len(), 1);
        let target = targets.first().expect("target");
        assert_eq!(target.set_constraint, SetConstraint::Any);
        assert_eq!(target.purpose, "main-dps");
        assert_eq!(
            target.main_stat_weight(SlotKey::Goblet, StatKey::AnemoDamageBonus),
            100
        );
    }

    #[test]
    fn fallback_targets_validate_for_every_role_and_element() {
        let character = CharacterKey::from_key("FutureCharacter").expect("character");
        for role in BuildRole::ALL {
            for element in Element::ALL {
                let target =
                    fallback_target(&character, Some(*element), *role).expect("fallback target");
                assert!(target.validate().is_ok());
                assert!(matches!(target.set_constraint, SetConstraint::Any));
                let expected = element_damage_stat(*element);
                let weight = target.main_stat_weight(SlotKey::Goblet, expected);
                if matches!(role, BuildRole::MainDps | BuildRole::SubDps) {
                    assert_eq!(weight, 100);
                }
            }
        }
        let no_element =
            fallback_target(&character, None, BuildRole::MainDps).expect("no-element fallback");
        assert_eq!(
            no_element.main_stat_weight(SlotKey::Goblet, StatKey::AtkPercent),
            100
        );
    }
}
