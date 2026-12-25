//! Character build target model and catalog validation.
//!
//! A build target binds one character purpose to a set constraint, accepted
//! main stats per slot, substat weights, optional crit-rate cap and
//! energy-recharge floor, and a priority value. Lower `priority` numbers sort
//! first, with the target identity as a stable tie-breaker.

use std::collections::{BTreeMap, BTreeSet};

use genshin_data::{
    entities::{Element, EntityCatalog},
    keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey},
};
use serde::{Deserialize, Serialize};

use crate::error::EngineError;

pub mod filters;

/// Maximum value of a main-stat or substat preference weight.
pub const MAX_WEIGHT: u8 = 100;

/// One artifact's main-stat acceptance weight for a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MainStatWeight {
    /// Slot the main-stat preference applies to.
    pub slot: SlotKey,
    /// Accepted main stat.
    pub stat: StatKey,
    /// Weight in `0..=100`; the strongest accepted stat for the slot is `1.0`.
    pub weight: u8,
}

/// Role archetype used by built-in templates and fallback generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BuildRole {
    /// On-field main damage dealer.
    MainDps,
    /// Off-field or quick-swap damage dealer.
    SubDps,
    /// Offensive or defensive support.
    Support,
    /// Healing-focused support.
    Healer,
    /// Shield-focused support.
    Shielder,
}

impl BuildRole {
    /// Every role in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::MainDps,
        Self::SubDps,
        Self::Support,
        Self::Healer,
        Self::Shielder,
    ];

    /// Returns the stable role slug used in default purpose names and IDs.
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::MainDps => "main-dps",
            Self::SubDps => "sub-dps",
            Self::Support => "support",
            Self::Healer => "healer",
            Self::Shielder => "shielder",
        }
    }

    /// Returns the default priority for a template of this role.
    pub const fn default_priority(self) -> u32 {
        match self {
            Self::MainDps => 10,
            Self::SubDps => 20,
            Self::Support => 30,
            Self::Healer | Self::Shielder => 40,
        }
    }
}

/// Artifact set constraint for one build target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum SetConstraint {
    /// Any combination of sets or off-piece artifacts is accepted.
    Any,
    /// Four pieces of one set are required for the 4-piece effect.
    FourPiece {
        /// Required artifact set.
        set_key: ArtifactSetKey,
    },
    /// Two pieces of each of two distinct sets are required.
    TwoPlusTwo {
        /// First two-piece set.
        first: ArtifactSetKey,
        /// Second two-piece set.
        second: ArtifactSetKey,
    },
}

impl SetConstraint {
    /// Validates key relationships inside the constraint shape.
    pub fn validate_shape(&self) -> Result<(), EngineError> {
        if let Self::TwoPlusTwo { first, second } = self
            && first == second
        {
            return Err(EngineError::InvalidBuildTarget(
                "two-plus-two sets must be distinct; use four-piece instead".into(),
            ));
        }
        Ok(())
    }
}

/// One complete build target for a character purpose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildTarget {
    /// Stable target identity, unique per UID.
    pub target_id: String,
    /// Character the target belongs to.
    pub character_key: CharacterKey,
    /// Purpose slug such as `main-dps` or a user-defined label.
    pub purpose: String,
    /// Required or preferred artifact set constraint.
    pub set_constraint: SetConstraint,
    /// Accepted main stats and weights for each slot.
    pub main_stat_weights: Vec<MainStatWeight>,
    /// Substat preference weights keyed by stat.
    pub substat_weights: BTreeMap<StatKey, u8>,
    /// Optional maximum artifact-layer crit rate percentage points counted.
    pub crit_rate_cap: Option<f64>,
    /// Optional minimum artifact-layer energy recharge percentage points.
    pub energy_recharge_min: Option<f64>,
    /// Priority order; smaller values sort first.
    pub priority: u32,
    /// Whether the planning view includes this target in optimization runs.
    #[serde(default = "default_target_enabled")]
    pub enabled: bool,
}

const fn default_target_enabled() -> bool {
    true
}

impl BuildTarget {
    /// Validates identity, weights, bounds, and set constraint shape.
    pub fn validate(&self) -> Result<(), EngineError> {
        if self.target_id.trim().is_empty() {
            return Err(EngineError::InvalidBuildTarget(
                "target_id must not be empty".into(),
            ));
        }
        if self.purpose.trim().is_empty() {
            return Err(EngineError::InvalidBuildTarget(
                "purpose must not be empty".into(),
            ));
        }
        self.set_constraint.validate_shape()?;
        let mut seen = BTreeSet::new();
        let mut slot_has_positive = BTreeMap::<SlotKey, bool>::new();
        for preference in &self.main_stat_weights {
            if preference.weight > MAX_WEIGHT {
                return Err(EngineError::InvalidBuildTarget(format!(
                    "main stat weight for {} {} exceeds {MAX_WEIGHT}",
                    preference.slot, preference.stat
                )));
            }
            if !seen.insert((preference.slot, preference.stat)) {
                return Err(EngineError::InvalidBuildTarget(format!(
                    "duplicate main stat weight for {} {}",
                    preference.slot, preference.stat
                )));
            }
            let positive = preference.weight > 0;
            slot_has_positive
                .entry(preference.slot)
                .and_modify(|current| *current |= positive)
                .or_insert(positive);
        }
        for slot in SlotKey::ALL {
            if !slot_has_positive.get(slot).copied().unwrap_or(false) {
                return Err(EngineError::InvalidBuildTarget(format!(
                    "slot {slot} needs at least one accepted main stat with positive weight"
                )));
            }
        }
        if self.substat_weights.is_empty() {
            return Err(EngineError::InvalidBuildTarget(
                "at least one substat weight is required".into(),
            ));
        }
        let mut any_substat_positive = false;
        for (stat, weight) in &self.substat_weights {
            if !is_substat_key(*stat) {
                return Err(EngineError::InvalidBuildTarget(format!(
                    "{stat} is not a valid artifact substat"
                )));
            }
            if *weight > MAX_WEIGHT {
                return Err(EngineError::InvalidBuildTarget(format!(
                    "substat weight for {stat} exceeds {MAX_WEIGHT}"
                )));
            }
            any_substat_positive |= *weight > 0;
        }
        if !any_substat_positive {
            return Err(EngineError::InvalidBuildTarget(
                "at least one substat weight must be positive".into(),
            ));
        }
        if let Some(cap) = self.crit_rate_cap
            && (!cap.is_finite() || !(0.0..=100.0).contains(&cap))
        {
            return Err(EngineError::InvalidBuildTarget(
                "crit_rate_cap must be finite and in 0..=100".into(),
            ));
        }
        if let Some(minimum) = self.energy_recharge_min
            && (!minimum.is_finite() || minimum < 0.0)
        {
            return Err(EngineError::InvalidBuildTarget(
                "energy_recharge_min must be finite and non-negative".into(),
            ));
        }
        Ok(())
    }

    /// Validates the target against a loaded character/artifact-set catalog.
    pub fn validate_against<C: ArtifactCatalog>(&self, catalog: &C) -> Result<(), EngineError> {
        self.validate()?;
        if !catalog.has_character(&self.character_key) {
            return Err(EngineError::MissingCharacter(
                self.character_key.to_string(),
            ));
        }
        match &self.set_constraint {
            SetConstraint::Any => {}
            SetConstraint::FourPiece { set_key } => {
                require_set_effect(catalog, set_key, 4)?;
            }
            SetConstraint::TwoPlusTwo { first, second } => {
                require_set_effect(catalog, first, 2)?;
                require_set_effect(catalog, second, 2)?;
            }
        }
        Ok(())
    }

    /// Returns the configured weight for one slot's main stat, defaulting to zero.
    pub fn main_stat_weight(&self, slot: SlotKey, stat: StatKey) -> u8 {
        self.main_stat_weights
            .iter()
            .find(|preference| preference.slot == slot && preference.stat == stat)
            .map_or(0, |preference| preference.weight)
    }

    /// Returns the strongest positive main-stat weight accepted for a slot.
    pub fn max_main_stat_weight(&self, slot: SlotKey) -> u8 {
        self.main_stat_weights
            .iter()
            .filter(|preference| preference.slot == slot)
            .map(|preference| preference.weight)
            .max()
            .unwrap_or(0)
    }

    /// Returns the configured substat weight, defaulting to zero.
    pub fn substat_weight(&self, stat: StatKey) -> u8 {
        self.substat_weights.get(&stat).copied().unwrap_or(0)
    }
}

/// Catalog lookups required to validate build templates and targets.
pub trait ArtifactCatalog {
    /// Returns whether the catalog contains a character key or Traveler alias.
    fn has_character(&self, key: &CharacterKey) -> bool;
    /// Returns the character's element when known.
    fn character_element(&self, key: &CharacterKey) -> Option<Element>;
    /// Returns whether an artifact set exists and which piece effects it grants.
    fn set_effects(&self, key: &ArtifactSetKey) -> Option<SetEffects>;
}

/// Piece-effect availability of one catalog artifact set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetEffects {
    /// Whether the set grants a two-piece effect.
    pub two_piece: bool,
    /// Whether the set grants a four-piece effect.
    pub four_piece: bool,
}

impl ArtifactCatalog for EntityCatalog {
    fn has_character(&self, key: &CharacterKey) -> bool {
        self.characters.iter().any(|character| {
            &character.key == key
                || character
                    .good_key_aliases()
                    .iter()
                    .any(|alias| alias == key)
        })
    }

    fn character_element(&self, key: &CharacterKey) -> Option<Element> {
        if let Some(character) = self
            .characters
            .iter()
            .find(|character| &character.key == key)
            && let Some(element) = character.element
        {
            return Some(element);
        }
        if let Some(character) = self.characters.iter().find(|character| {
            character
                .good_key_aliases()
                .iter()
                .any(|alias| alias == key)
        }) && let Some(element) = character.element
        {
            return Some(element);
        }
        key.as_str()
            .strip_prefix("Traveler")
            .and_then(|suffix| Element::from_key(suffix).ok())
    }

    fn set_effects(&self, key: &ArtifactSetKey) -> Option<SetEffects> {
        self.artifact_sets
            .iter()
            .find(|set| &set.key == key)
            .map(|set| SetEffects {
                two_piece: set.two_piece_effect.is_some(),
                four_piece: set.four_piece_effect.is_some(),
            })
    }
}

fn require_set_effect<C: ArtifactCatalog>(
    catalog: &C,
    set_key: &ArtifactSetKey,
    pieces: u8,
) -> Result<(), EngineError> {
    let effects = catalog
        .set_effects(set_key)
        .ok_or_else(|| EngineError::MissingArtifactSet(set_key.to_string()))?;
    let available = match pieces {
        4 => effects.four_piece,
        _ => effects.two_piece,
    };
    if available {
        Ok(())
    } else {
        Err(EngineError::MissingSetEffect {
            key: set_key.to_string(),
            pieces,
        })
    }
}

/// Returns whether a stat can appear as an artifact substat.
pub const fn is_substat_key(stat: StatKey) -> bool {
    matches!(
        stat,
        StatKey::Hp
            | StatKey::HpPercent
            | StatKey::Atk
            | StatKey::AtkPercent
            | StatKey::Def
            | StatKey::DefPercent
            | StatKey::ElementalMastery
            | StatKey::EnergyRecharge
            | StatKey::CritRate
            | StatKey::CritDamage
    )
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture setup and assertions fail fast with their context"
)]
mod tests {
    use super::*;
    use crate::test_support::crit_target;

    #[test]
    fn valid_target_reports_weights_and_defaults_to_zero() {
        let target = crit_target("crit");
        assert!(target.validate().is_ok());
        assert_eq!(target.main_stat_weight(SlotKey::Flower, StatKey::Hp), 100);
        assert_eq!(
            target.main_stat_weight(SlotKey::Flower, StatKey::AtkPercent),
            0
        );
        assert_eq!(target.max_main_stat_weight(SlotKey::Circlet), 100);
        assert_eq!(target.substat_weight(StatKey::CritRate), 100);
        assert_eq!(target.substat_weight(StatKey::Hp), 0);
    }

    #[test]
    fn validation_rejects_weights_duplicates_and_bad_constraints() {
        let base = crit_target("crit");
        let mut overweight = base.clone();
        overweight.substat_weights.insert(StatKey::CritRate, 101);
        assert!(overweight.validate().is_err());

        let mut duplicate = base.clone();
        duplicate.main_stat_weights.push(MainStatWeight {
            slot: SlotKey::Flower,
            stat: StatKey::Hp,
            weight: 50,
        });
        assert!(duplicate.validate().is_err());

        let mut missing_slot = base.clone();
        missing_slot
            .main_stat_weights
            .retain(|weight| weight.slot != SlotKey::Goblet);
        assert!(missing_slot.validate().is_err());

        let mut zero_main = base.clone();
        for weight in &mut zero_main.main_stat_weights {
            if weight.slot == SlotKey::Circlet {
                weight.weight = 0;
            }
        }
        assert!(zero_main.validate().is_err());

        let mut bad_substat = base.clone();
        bad_substat
            .substat_weights
            .insert(StatKey::PyroDamageBonus, 100);
        assert!(bad_substat.validate().is_err());

        let mut empty_substats = base.clone();
        empty_substats.substat_weights.clear();
        assert!(empty_substats.validate().is_err());

        let mut zero_substats = base.clone();
        for weight in zero_substats.substat_weights.values_mut() {
            *weight = 0;
        }
        assert!(zero_substats.validate().is_err());

        let mut bad_cap = base.clone();
        bad_cap.crit_rate_cap = Some(120.0);
        assert!(bad_cap.validate().is_err());

        let mut bad_er = base.clone();
        bad_er.energy_recharge_min = Some(-1.0);
        assert!(bad_er.validate().is_err());

        let mut same_sets = base.clone();
        let set = ArtifactSetKey::from_key("EmblemOfSeveredFate").expect("valid set");
        same_sets.set_constraint = SetConstraint::TwoPlusTwo {
            first: set.clone(),
            second: set,
        };
        assert!(same_sets.validate().is_err());

        let mut empty_id = base.clone();
        empty_id.target_id.clear();
        assert!(empty_id.validate().is_err());

        let mut empty_purpose = base;
        empty_purpose.purpose = "  ".into();
        assert!(empty_purpose.validate().is_err());
    }

    #[test]
    fn catalog_validation_checks_character_set_and_effect_availability() {
        struct FakeCatalog {
            characters: Vec<CharacterKey>,
            sets: BTreeMap<ArtifactSetKey, SetEffects>,
        }
        impl ArtifactCatalog for FakeCatalog {
            fn has_character(&self, key: &CharacterKey) -> bool {
                self.characters.contains(key)
            }

            fn character_element(&self, _key: &CharacterKey) -> Option<Element> {
                None
            }

            fn set_effects(&self, key: &ArtifactSetKey) -> Option<SetEffects> {
                self.sets.get(key).copied()
            }
        }

        let character = CharacterKey::from_key("HuTao").expect("character");
        let set = ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("set");
        let mut catalog = FakeCatalog {
            characters: vec![character.clone()],
            sets: BTreeMap::from([(
                set.clone(),
                SetEffects {
                    two_piece: true,
                    four_piece: false,
                },
            )]),
        };
        let mut target = crit_target("catalog");
        target.set_constraint = SetConstraint::FourPiece {
            set_key: set.clone(),
        };
        assert!(matches!(
            target.validate_against(&catalog),
            Err(EngineError::MissingSetEffect { pieces: 4, .. })
        ));
        catalog.sets.get_mut(&set).expect("set").four_piece = true;
        assert!(target.validate_against(&catalog).is_ok());

        target.character_key = CharacterKey::from_key("MissingChar").expect("character");
        assert!(matches!(
            target.validate_against(&catalog),
            Err(EngineError::MissingCharacter(_))
        ));

        target.character_key = character;
        target.set_constraint = SetConstraint::FourPiece {
            set_key: ArtifactSetKey::from_key("MissingSet").expect("set"),
        };
        assert!(matches!(
            target.validate_against(&catalog),
            Err(EngineError::MissingArtifactSet(_))
        ));

        target.set_constraint = SetConstraint::Any;
        assert!(target.validate_against(&catalog).is_ok());
    }
}
