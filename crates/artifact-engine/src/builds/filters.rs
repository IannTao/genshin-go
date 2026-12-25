//! Merges enabled build targets into minimal per-set, per-slot filter rules.
//!
//! Every target contributes its accepted main stats and key substats to each
//! artifact set it can use. Identical clauses from different characters or
//! purposes are merged once while keeping the linked targets visible, so the
//! result can be read side by side with the game's automatic-lock settings or
//! a domain cheat sheet.

use std::collections::BTreeMap;

use genshin_data::keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey};
use serde::{Deserialize, Serialize};

use crate::{
    builds::{BuildTarget, SetConstraint, is_substat_key},
    error::EngineError,
};

/// Minimum substat weight kept as a key substat clause.
pub const KEY_SUBSTAT_MIN_WEIGHT: u8 = 50;

/// Maximum number of key substats kept for one slot filter.
pub const MAX_KEY_SUBSTAS: usize = 4;

/// One build target linked to a merged filter group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterTarget {
    /// Stable target identity.
    pub target_id: String,
    /// Character the target belongs to.
    pub character_key: CharacterKey,
    /// Purpose slug or user-defined label.
    pub purpose: String,
    /// Priority order; smaller values sort first.
    pub priority: u32,
}

/// Merged main-stat and key-substat clauses for one slot in one set group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotFilter {
    /// Artifact slot the clauses apply to.
    pub slot: SlotKey,
    /// Deduplicated accepted main stats ordered by strongest weight.
    pub main_stats: Vec<StatKey>,
    /// Deduplicated key substats ordered by strongest weight.
    pub key_substats: Vec<StatKey>,
    /// Targets whose rules contributed to this slot.
    pub targets: Vec<FilterTarget>,
}

/// One artifact-set group of merged slot filters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetFilter {
    /// Required artifact set, or `None` for any-set/generic targets.
    pub set_key: Option<ArtifactSetKey>,
    /// Non-empty slot filters ordered by slot declaration order.
    pub slots: Vec<SlotFilter>,
    /// Every target linked to this set group.
    pub targets: Vec<FilterTarget>,
}

/// Complete merged filter plan produced from enabled build targets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterPlan {
    /// Set groups ordered by the first contributing target priority.
    pub sets: Vec<SetFilter>,
    /// Number of enabled build targets merged.
    pub target_count: usize,
    /// Total slot-level rule rows across all set groups.
    pub clause_count: usize,
}

#[derive(Clone, Debug)]
struct GroupAccumulator {
    set_key: Option<ArtifactSetKey>,
    slots: [SlotAccumulator; 5],
    targets: Vec<FilterTarget>,
}

#[derive(Clone, Debug, Default)]
struct SlotAccumulator {
    main_weights: BTreeMap<StatKey, u8>,
    substat_weights: BTreeMap<StatKey, u8>,
    targets: Vec<FilterTarget>,
}

fn slot_index(slot: SlotKey) -> usize {
    match slot {
        SlotKey::Flower => 0,
        SlotKey::Plume => 1,
        SlotKey::Sands => 2,
        SlotKey::Goblet => 3,
        SlotKey::Circlet => 4,
    }
}

fn stat_index(stat: StatKey) -> usize {
    StatKey::ALL
        .iter()
        .position(|candidate| *candidate == stat)
        .unwrap_or(usize::MAX)
}

fn target_from(target: &BuildTarget) -> FilterTarget {
    FilterTarget {
        target_id: target.target_id.clone(),
        character_key: target.character_key.clone(),
        purpose: target.purpose.clone(),
        priority: target.priority,
    }
}

fn push_target(targets: &mut Vec<FilterTarget>, target: &FilterTarget) {
    if !targets
        .iter()
        .any(|existing| existing.target_id == target.target_id)
    {
        targets.push(target.clone());
    }
}

fn constraint_sets(constraint: &SetConstraint) -> Vec<Option<ArtifactSetKey>> {
    match constraint {
        SetConstraint::Any => vec![None],
        SetConstraint::FourPiece { set_key } => vec![Some(set_key.clone())],
        SetConstraint::TwoPlusTwo { first, second } => {
            vec![Some(first.clone()), Some(second.clone())]
        }
    }
}

/// Merges all supplied enabled targets into compressed per-set slot rules.
///
/// Targets with the same set constraint share one group; duplicate main-stat
/// and key-substat clauses disappear while each target stays linked to the
/// group and slot it contributed to.
pub fn merge_filters(targets: &[BuildTarget]) -> Result<FilterPlan, EngineError> {
    let mut ordered: Vec<&BuildTarget> = targets.iter().collect();
    ordered.sort_by(|left, right| {
        left.priority
            .cmp(&right.priority)
            .then_with(|| left.target_id.cmp(&right.target_id))
    });
    let mut groups: Vec<GroupAccumulator> = Vec::new();
    for target in &ordered {
        target.validate()?;
        let linked = target_from(target);
        for set_key in constraint_sets(&target.set_constraint) {
            let group_position = groups.iter().position(|group| group.set_key == set_key);
            let position = if let Some(position) = group_position {
                position
            } else {
                groups.push(GroupAccumulator {
                    set_key: set_key.clone(),
                    slots: std::array::from_fn(|_| SlotAccumulator::default()),
                    targets: Vec::new(),
                });
                groups.len().saturating_sub(1)
            };
            let Some(group) = groups.get_mut(position) else {
                continue;
            };
            push_target(&mut group.targets, &linked);
            for slot in SlotKey::ALL {
                let Some(accumulator) = group.slots.get_mut(slot_index(*slot)) else {
                    continue;
                };
                push_target(&mut accumulator.targets, &linked);
                for preference in &target.main_stat_weights {
                    if preference.slot == *slot && preference.weight > 0 {
                        accumulator
                            .main_weights
                            .entry(preference.stat)
                            .and_modify(|weight| *weight = (*weight).max(preference.weight))
                            .or_insert(preference.weight);
                    }
                }
                for (stat, weight) in &target.substat_weights {
                    if *weight > 0 && is_substat_key(*stat) {
                        accumulator
                            .substat_weights
                            .entry(*stat)
                            .and_modify(|current| *current = (*current).max(*weight))
                            .or_insert(*weight);
                    }
                }
            }
        }
    }
    let mut sets = Vec::with_capacity(groups.len());
    let mut clause_count = 0_usize;
    for group in groups {
        let mut slots = Vec::new();
        for slot in SlotKey::ALL {
            let Some(accumulator) = group.slots.get(slot_index(*slot)) else {
                continue;
            };
            if accumulator.main_weights.is_empty() && accumulator.substat_weights.is_empty() {
                continue;
            }
            let main_stats = ranked_stats(&accumulator.main_weights);
            let key_substats = key_substats(&accumulator.substat_weights);
            clause_count = clause_count.saturating_add(1);
            slots.push(SlotFilter {
                slot: *slot,
                main_stats,
                key_substats,
                targets: accumulator.targets.clone(),
            });
        }
        if !slots.is_empty() {
            sets.push(SetFilter {
                set_key: group.set_key,
                slots,
                targets: group.targets,
            });
        }
    }
    Ok(FilterPlan {
        sets,
        target_count: ordered.len(),
        clause_count,
    })
}

fn ranked_stats(weights: &BTreeMap<StatKey, u8>) -> Vec<StatKey> {
    let mut entries: Vec<(StatKey, u8)> = weights
        .iter()
        .map(|(stat, weight)| (*stat, *weight))
        .collect();
    entries.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then_with(|| stat_index(left.0).cmp(&stat_index(right.0)))
    });
    entries.into_iter().map(|(stat, _)| stat).collect()
}

fn key_substats(weights: &BTreeMap<StatKey, u8>) -> Vec<StatKey> {
    let mut ranked = ranked_stats(weights);
    let strong_count = ranked
        .iter()
        .filter(|stat| weights.get(stat).copied().unwrap_or(0) >= KEY_SUBSTAT_MIN_WEIGHT)
        .count();
    if strong_count > 0 {
        ranked.truncate(strong_count.min(MAX_KEY_SUBSTAS));
    } else {
        ranked.truncate(3.min(MAX_KEY_SUBSTAS));
    }
    ranked
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture setup and assertions fail fast with their context"
)]
mod tests {
    use std::collections::BTreeMap;

    use genshin_data::keys::{CharacterKey, SlotKey, StatKey};

    use super::*;
    use crate::{
        builds::{MainStatWeight, SetConstraint},
        test_support::target_with_weights,
    };

    fn target(id: &str, priority: u32, character: &str, set: SetConstraint) -> BuildTarget {
        let mut target = target_with_weights(
            id,
            &[
                ("critRate_", 100),
                ("critDMG_", 90),
                ("atk_", 40),
                ("eleMas", 10),
            ],
            Some(100.0),
            None,
        );
        target.priority = priority;
        target.character_key = CharacterKey::from_key(character).expect("character fixture");
        target.set_constraint = set;
        target
    }

    #[test]
    fn duplicate_targets_compress_and_keep_linked_characters() {
        let set = ArtifactSetKey::from_key("EmblemOfSeveredFate").expect("set fixture");
        let first = target(
            "raiden",
            10,
            "RaidenShogun",
            SetConstraint::FourPiece {
                set_key: set.clone(),
            },
        );
        let second = target(
            "xingqiu",
            20,
            "Xingqiu",
            SetConstraint::FourPiece { set_key: set },
        );
        let plan = merge_filters(&[second, first]).expect("valid filter plan");
        assert_eq!(plan.target_count, 2);
        assert_eq!(plan.sets.len(), 1);
        assert_eq!(plan.clause_count, 5);
        let group = plan.sets.first().expect("set group");
        assert_eq!(
            group.set_key.as_ref().map(ArtifactSetKey::as_str),
            Some("EmblemOfSeveredFate")
        );
        let characters: Vec<&str> = group
            .targets
            .iter()
            .map(|target| target.character_key.as_str())
            .collect();
        assert_eq!(characters, ["RaidenShogun", "Xingqiu"]);
        let sands = group
            .slots
            .iter()
            .find(|slot| slot.slot == SlotKey::Sands)
            .expect("sands filter");
        assert_eq!(
            sands.main_stats,
            [StatKey::AtkPercent, StatKey::EnergyRecharge]
        );
        let circlet = group
            .slots
            .iter()
            .find(|slot| slot.slot == SlotKey::Circlet)
            .expect("circlet filter");
        assert_eq!(circlet.main_stats, [StatKey::CritRate, StatKey::CritDamage]);
        assert_eq!(
            circlet.key_substats,
            [StatKey::CritRate, StatKey::CritDamage]
        );
        assert_eq!(circlet.targets.len(), 2);
    }

    #[test]
    fn two_plus_two_sets_and_any_set_merge_into_distinct_groups() {
        let first = ArtifactSetKey::from_key("TenacityOfTheMillelith").expect("set fixture");
        let second = ArtifactSetKey::from_key("VourukashasGlow").expect("set fixture");
        let generic = target("generic", 30, "Traveler", SetConstraint::Any);
        let mixed = target(
            "nilou",
            10,
            "Nilou",
            SetConstraint::TwoPlusTwo {
                first: first.clone(),
                second: second.clone(),
            },
        );
        let plan = merge_filters(&[mixed, generic]).expect("valid filter plan");
        assert_eq!(plan.sets.len(), 3);
        assert_eq!(
            plan.sets
                .first()
                .and_then(|set| set.set_key.as_ref())
                .map(ArtifactSetKey::as_str),
            Some("TenacityOfTheMillelith")
        );
        assert_eq!(
            plan.sets
                .get(1)
                .and_then(|set| set.set_key.as_ref())
                .map(ArtifactSetKey::as_str),
            Some("VourukashasGlow")
        );
        assert_eq!(plan.sets.get(2).and_then(|set| set.set_key.as_ref()), None);
        assert_eq!(plan.sets.get(2).map(|set| set.targets.len()), Some(1));
    }

    #[test]
    fn key_substats_drop_low_weights_and_keep_at_most_four() {
        let mut target = target("many", 10, "HuTao", SetConstraint::Any);
        target.substat_weights = BTreeMap::from([
            (StatKey::CritRate, 100),
            (StatKey::CritDamage, 95),
            (StatKey::HpPercent, 80),
            (StatKey::ElementalMastery, 60),
            (StatKey::AtkPercent, 50),
            (StatKey::EnergyRecharge, 20),
        ]);
        target.main_stat_weights = vec![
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
                stat: StatKey::HpPercent,
                weight: 100,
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
        ];
        let plan = merge_filters(&[target]).expect("valid plan");
        let slot = plan
            .sets
            .first()
            .and_then(|set| set.slots.first())
            .expect("first slot");
        assert_eq!(slot.key_substats.len(), MAX_KEY_SUBSTAS);
        assert_eq!(
            slot.key_substats,
            [
                StatKey::CritRate,
                StatKey::CritDamage,
                StatKey::HpPercent,
                StatKey::ElementalMastery
            ]
        );
    }

    #[test]
    fn empty_input_and_validation_errors_are_handled() {
        let plan = merge_filters(&[]).expect("empty plan");
        assert_eq!(plan.target_count, 0);
        assert_eq!(plan.sets.len(), 0);
        assert_eq!(plan.clause_count, 0);

        let mut invalid = target("bad", 10, "HuTao", SetConstraint::Any);
        invalid.substat_weights.insert(StatKey::CritRate, 101);
        assert!(merge_filters(&[invalid]).is_err());
    }
}
