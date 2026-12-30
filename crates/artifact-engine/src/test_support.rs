//! Shared fixtures for `artifact-engine` unit tests.

use std::collections::BTreeMap;

use genshin_data::{
    entities::Element,
    keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey},
};

use crate::{
    builds::{ArtifactCatalog, BuildTarget, MainStatWeight, SetConstraint, SetEffects},
    model::{Artifact, ArtifactId, ArtifactSubstat},
};

/// Single test catalog shared by build-target, template, and triage tests.
#[derive(Clone, Default)]
pub(crate) struct FakeCatalog {
    pub(crate) characters: BTreeMap<CharacterKey, Option<Element>>,
    pub(crate) sets: BTreeMap<ArtifactSetKey, SetEffects>,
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

pub(crate) fn stat_key(raw: &str) -> StatKey {
    StatKey::from_key(raw).expect("valid stat key fixture")
}

pub(crate) fn slot_key(raw: &str) -> SlotKey {
    SlotKey::from_key(raw).expect("valid slot key fixture")
}

pub(crate) fn set_key(raw: &str) -> ArtifactSetKey {
    ArtifactSetKey::from_key(raw).expect("valid set key fixture")
}

pub(crate) fn substat(key: &str, value: f64, rolls: &[f64]) -> ArtifactSubstat {
    ArtifactSubstat {
        key: stat_key(key),
        value,
        initial_value: rolls.first().copied(),
        rolls: rolls.to_vec(),
    }
}

pub(crate) fn artifact(
    id: &str,
    set: &str,
    slot: SlotKey,
    rarity: u8,
    level: u8,
    main_stat: StatKey,
    substats: Vec<ArtifactSubstat>,
) -> Artifact {
    Artifact {
        id: ArtifactId::new(id).expect("non-empty artifact id fixture"),
        set_key: set_key(set),
        slot,
        rarity,
        level,
        main_stat,
        substats,
        unactivated_substats: Vec::new(),
        location: None,
        locked: false,
    }
}

pub(crate) fn target_with_weights(
    target_id: &str,
    substats: &[(&str, u8)],
    crit_rate_cap: Option<f64>,
    energy_recharge_min: Option<f64>,
) -> BuildTarget {
    BuildTarget {
        target_id: target_id.into(),
        character_key: genshin_data::keys::CharacterKey::from_key("HuTao")
            .expect("valid character key fixture"),
        purpose: "main-dps".into(),
        set_constraint: SetConstraint::Any,
        main_stat_weights: vec![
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
            MainStatWeight {
                slot: SlotKey::Sands,
                stat: StatKey::AtkPercent,
                weight: 100,
            },
            MainStatWeight {
                slot: SlotKey::Sands,
                stat: StatKey::EnergyRecharge,
                weight: 70,
            },
            MainStatWeight {
                slot: SlotKey::Goblet,
                stat: StatKey::PyroDamageBonus,
                weight: 100,
            },
            MainStatWeight {
                slot: SlotKey::Circlet,
                stat: StatKey::CritRate,
                weight: 100,
            },
            MainStatWeight {
                slot: SlotKey::Circlet,
                stat: StatKey::CritDamage,
                weight: 100,
            },
        ],
        substat_weights: substats
            .iter()
            .map(|&(key, weight)| (stat_key(key), weight))
            .collect::<BTreeMap<_, _>>(),
        crit_rate_cap,
        energy_recharge_min,
        priority: 10,
        enabled: true,
    }
}

pub(crate) fn crit_target(target_id: &str) -> BuildTarget {
    target_with_weights(
        target_id,
        &[
            ("critRate_", 100),
            ("critDMG_", 100),
            ("atk_", 60),
            ("eleMas", 40),
            ("enerRech_", 20),
        ],
        Some(100.0),
        None,
    )
}
