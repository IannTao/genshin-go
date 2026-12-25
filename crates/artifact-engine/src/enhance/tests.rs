#![expect(
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::items_after_statements,
    clippy::cloned_ref_to_slice_refs,
    clippy::assert_is_empty,
    clippy::needless_range_loop,
    clippy::if_same_then_else,
    clippy::match_same_arms,
    clippy::unreadable_literal,
    reason = "deterministic distribution, convolution, baseline and performance fixtures fail fast with their context"
)]

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::Instant,
};

use genshin_data::{
    entities::Rarity,
    keys::{CharacterKey, SlotKey, StatKey},
};

use super::*;
use crate::{
    builds::{BuildTarget, SetConstraint},
    scoring::ScoringEngine,
    test_support::{artifact, crit_target, set_key, stat_key, substat},
};

fn scoring() -> ScoringEngine {
    ScoringEngine::baseline().expect("scoring engine")
}

fn tier(engine: &ScoringEngine, stat: &str) -> f64 {
    engine
        .substat_reference(Rarity::Five, stat_key(stat))
        .expect("five star tier")
        .max
}

fn assert_close(left: f64, right: f64, tolerance: f64) {
    assert!(
        (left - right).abs() <= tolerance,
        "expected {left} to be close to {right} within {tolerance}"
    );
}

fn probability_sum(distribution: &EnhanceDistribution) -> f64 {
    distribution
        .outcomes
        .iter()
        .map(|outcome| outcome.probability)
        .sum()
}

fn outcome_value(outcome: &EnhanceOutcome, stat: StatKey) -> Option<f64> {
    outcome
        .substats
        .iter()
        .find(|substat| substat.key == stat)
        .map(|substat| substat.value)
}

fn maxed_artifact(
    id: &str,
    set: &str,
    slot: SlotKey,
    main: StatKey,
    substats: Vec<ArtifactSubstat>,
) -> Artifact {
    artifact(id, set, slot, 5, 20, main, substats)
}

#[test]
fn three_substat_known_fourth_activates_fixed_key_and_tier() {
    let engine = scoring();
    let mut known = artifact(
        "known-fourth",
        "GoldenTroupe",
        SlotKey::Flower,
        5,
        0,
        StatKey::Hp,
        vec![
            substat("critRate_", 3.11, &[3.11]),
            substat("critDMG_", 6.22, &[6.22]),
            substat("hp_", 4.66, &[4.66]),
        ],
    );
    known.unactivated_substats = vec![ArtifactSubstat {
        key: StatKey::ElementalMastery,
        value: 16.32,
        initial_value: None,
        rolls: Vec::new(),
    }];
    let distribution = substat_distribution(&known, &engine).expect("known fourth");
    assert!(!distribution.unknown_fourth);
    assert_eq!(distribution.remaining_checkpoints, 5);
    assert_eq!(distribution.next_checkpoint, 4);
    assert!(distribution.outcomes.len() > 16);
    assert_close(probability_sum(&distribution), 1.0, 1e-9);
    let no_em_roll_probability: f64 = distribution
        .outcomes
        .iter()
        .filter(|outcome| outcome_value(outcome, StatKey::ElementalMastery) == Some(16.32))
        .map(|outcome| outcome.probability)
        .sum();
    // The fourth line activates deterministically at 16.32; four normal rolls
    // avoid it with probability (3/4)^4 = 81/256.
    assert_close(no_em_roll_probability, 81.0 / 256.0, 1e-9);
    for outcome in &distribution.outcomes {
        assert_eq!(outcome.substats.len(), 4);
        let stats: BTreeSet<StatKey> = outcome.substats.iter().map(|item| item.key).collect();
        assert!(stats.contains(&StatKey::ElementalMastery));
        assert!(stats.contains(&StatKey::CritRate));
    }

    let mut uniform = artifact(
        "uniform-fourth",
        "GoldenTroupe",
        SlotKey::Flower,
        5,
        16,
        StatKey::Hp,
        vec![
            substat("critRate_", 6.22, &[3.11, 3.11]),
            substat("critDMG_", 12.44, &[6.22, 6.22]),
            substat("hp_", 9.32, &[4.66, 4.66]),
        ],
    );
    uniform.unactivated_substats = vec![ArtifactSubstat {
        key: StatKey::ElementalMastery,
        value: 0.0,
        initial_value: None,
        rolls: Vec::new(),
    }];
    let uniform_distribution = substat_distribution(&uniform, &engine).expect("uniform activation");
    assert_eq!(uniform_distribution.outcomes.len(), 4);
    assert_close(probability_sum(&uniform_distribution), 1.0, 1e-9);
    for outcome in &uniform_distribution.outcomes {
        assert_close(outcome.probability, 0.25, 1e-9);
    }
    let values: BTreeSet<i64> = uniform_distribution
        .outcomes
        .iter()
        .filter_map(|outcome| outcome_value(outcome, StatKey::ElementalMastery))
        .map(scale_value)
        .collect();
    assert_eq!(values.len(), 4);

    let mut exact = uniform.clone();
    exact.unactivated_substats[0].value = 16.32;
    let exact_distribution = substat_distribution(&exact, &engine).expect("exact activation");
    assert_eq!(exact_distribution.outcomes.len(), 1);
    assert_close(exact_distribution.outcomes[0].probability, 1.0, 1e-9);
    assert_close(
        outcome_value(&exact_distribution.outcomes[0], StatKey::ElementalMastery)
            .expect("em value"),
        16.32,
        1e-9,
    );
}

#[test]
fn three_substat_without_unactivated_enumerates_weighted_fourth_key() {
    let engine = scoring();
    let unknown = artifact(
        "unknown-fourth",
        "GoldenTroupe",
        SlotKey::Flower,
        5,
        16,
        StatKey::Hp,
        vec![
            substat("critRate_", 6.22, &[3.11, 3.11]),
            substat("critDMG_", 12.44, &[6.22, 6.22]),
            substat("hp_", 9.32, &[4.66, 4.66]),
        ],
    );
    let distribution = substat_distribution(&unknown, &engine).expect("unknown fourth");
    assert!(distribution.unknown_fourth);
    assert_close(probability_sum(&distribution), 1.0, 1e-9);
    // Level 16 consumes only the activation checkpoint, so each outcome has one
    // fourth key with uniform tier probability and no normal roll.
    let active: BTreeSet<StatKey> = [StatKey::CritRate, StatKey::CritDamage, StatKey::HpPercent]
        .into_iter()
        .collect();
    let mut probability_by_key: BTreeMap<StatKey, f64> = BTreeMap::new();
    for outcome in &distribution.outcomes {
        let extra: Vec<StatKey> = outcome
            .substats
            .iter()
            .map(|item| item.key)
            .filter(|key| !active.contains(key))
            .collect();
        assert_eq!(extra.len(), 1);
        *probability_by_key.entry(extra[0]).or_insert(0.0) += outcome.probability;
    }
    assert!(!probability_by_key.contains_key(&StatKey::Hp));
    assert!(!probability_by_key.contains_key(&StatKey::CritRate));
    // Allowed keys: atk 6, def 6, atk_ 4, def_ 4, eleMas 4, enerRech_ 4 (sum 28).
    assert_close(
        probability_by_key
            .get(&StatKey::ElementalMastery)
            .copied()
            .unwrap_or(0.0),
        4.0 / 28.0,
        1e-9,
    );
    assert_close(
        probability_by_key
            .get(&StatKey::Atk)
            .copied()
            .unwrap_or(0.0),
        6.0 / 28.0,
        1e-9,
    );
    assert_eq!(distribution.outcomes.len(), 6 * 4);
}

#[test]
fn four_substat_stages_have_exact_unit_mass_and_monotone_future_expectation() {
    let engine = scoring();
    let cr = tier(&engine, "critRate_");
    let cd = tier(&engine, "critDMG_");
    let hp = tier(&engine, "hp_");
    let atk = tier(&engine, "atk_");
    let target = crit_target("stages");
    let mut previous_future_expectation = f64::INFINITY;
    for (used, level) in [(0_u8, 0_u8), (1, 4), (2, 8), (3, 12), (4, 16)] {
        let mut substats = vec![
            substat("critRate_", cr, &[cr]),
            substat("critDMG_", cd, &[cd]),
            substat("hp_", hp, &[hp]),
            substat("atk_", atk, &[atk]),
        ];
        let used_usize = usize::from(used);
        for index in 0..used_usize {
            let extra = match index % 4 {
                0 => ("critRate_", cr),
                1 => ("critDMG_", cd),
                2 => ("hp_", hp),
                _ => ("atk_", atk),
            };
            if let Some(substat) = substats
                .iter_mut()
                .find(|item| item.key == stat_key(extra.0))
            {
                substat.rolls.push(extra.1);
                substat.value += extra.1;
            }
        }
        let item = artifact(
            "stages",
            "GladiatorsFinale",
            SlotKey::Flower,
            5,
            level,
            StatKey::Hp,
            substats,
        );
        let distribution = substat_distribution(&item, &engine).expect("stage distribution");
        assert_eq!(distribution.remaining_checkpoints, 5 - used);
        assert_eq!(distribution.next_checkpoint, (used + 1) * 4);
        assert_close(probability_sum(&distribution), 1.0, 1e-9);
        let remaining = u32::from(5 - used);
        if remaining == 1 {
            assert_eq!(distribution.outcomes.len(), 16);
            for outcome in &distribution.outcomes {
                assert_close(outcome.probability, 1.0 / 16.0, 1e-9);
            }
        }
        let current_weighted = crate::enhance::artifact_metrics(&engine, &target, &item, 20, None)
            .expect("metrics")
            .effect;
        let current_weighted = current_weighted.noncrit + current_weighted.crit;
        let future_expectation: f64 = distribution
            .outcomes
            .iter()
            .map(|outcome| {
                let weighted: f64 = outcome
                    .substats
                    .iter()
                    .filter(|entry| entry.key != StatKey::Hp)
                    .map(|entry| {
                        let effect = substat_effect(&engine, &target, entry.key, entry.value)
                            .expect("effect");
                        effect.noncrit + effect.crit
                    })
                    .sum();
                outcome.probability * (weighted - current_weighted)
            })
            .sum();
        let expected_roll = (cr + cd + hp + atk) / 4.0 * (1.0 + 1.0 + 0.6 + 0.0);
        let _ = expected_roll;
        assert!(
            future_expectation > 0.0,
            "stage +{level} should have positive future expectation"
        );
        if used > 0 {
            assert!(
                future_expectation < previous_future_expectation + 1e-6,
                "future expectation should shrink as checkpoints are consumed: \
                 +{level} gave {future_expectation}, previous {previous_future_expectation}"
            );
        }
        previous_future_expectation = future_expectation;
    }
}

fn target_for(
    id: &str,
    character: &str,
    constraint: SetConstraint,
    cap: Option<f64>,
    er_min: Option<f64>,
) -> BuildTarget {
    let mut target = crit_target(id);
    target.character_key = CharacterKey::from_key(character).expect("character key");
    target.set_constraint = constraint;
    target.crit_rate_cap = cap;
    target.energy_recharge_min = er_min;
    target.priority = 10;
    target.enabled = true;
    target
}

fn forced_best_score(
    engine: &ScoringEngine,
    target: &BuildTarget,
    maxed: &[Artifact],
    candidate_final: &Artifact,
) -> Option<f64> {
    let other_slots: Vec<SlotKey> = SlotKey::ALL
        .iter()
        .copied()
        .filter(|slot| *slot != candidate_final.slot)
        .collect();
    let mut best: Option<f64> = None;
    let choices: Vec<Vec<&Artifact>> = other_slots
        .iter()
        .map(|slot| {
            maxed
                .iter()
                .filter(|artifact| {
                    artifact.slot == *slot
                        && artifact.level >= max_level_for_rarity(artifact.rarity).unwrap_or(20)
                })
                .collect::<Vec<_>>()
        })
        .collect();
    fn instance_recurse(
        index: usize,
        chosen: &mut Vec<Artifact>,
        choices: &[Vec<&Artifact>],
        candidate_final: &Artifact,
        engine: &ScoringEngine,
        target: &BuildTarget,
        best: &mut Option<f64>,
    ) {
        if index == choices.len() {
            let mut set = chosen.clone();
            set.push(candidate_final.clone());
            let Ok(score) = engine.score_set(&set, target) else {
                return;
            };
            if !score.set_constraint_satisfied {
                return;
            }
            if target.energy_recharge_min.is_some() && !score.meets_energy_recharge_min {
                return;
            }
            let normalized = score.normalized_score;
            *best = Some(best.map_or(normalized, |current| current.max(normalized)));
            return;
        }
        for artifact in &choices[index] {
            chosen.push((*artifact).clone());
            instance_recurse(
                index + 1,
                chosen,
                choices,
                candidate_final,
                engine,
                target,
                best,
            );
            chosen.pop();
        }
    }
    instance_recurse(
        0,
        &mut Vec::new(),
        &choices,
        candidate_final,
        engine,
        target,
        &mut best,
    );
    best
}

#[test]
fn prediction_matches_brute_force_with_four_piece_off_piece_rearrangement() {
    let engine = scoring();
    let cr = tier(&engine, "critRate_");
    let cd = tier(&engine, "critDMG_");
    let hp = tier(&engine, "hp_");
    let atk = tier(&engine, "atk_");
    let constraint = SetConstraint::FourPiece {
        set_key: set_key("SetA"),
    };
    let target = target_for("rearrange", "HuTao", constraint, Some(100.0), None);
    // Baseline max-level set: four SetA pieces plus a strong SetB circlet.
    // Forcing a SetB flower must move the off-piece to the flower slot and use
    // the weaker SetA circlet from the maxed pool.
    let maxed = vec![
        maxed_artifact(
            "max-a-flower",
            "SetA",
            SlotKey::Flower,
            StatKey::Hp,
            vec![substat("critRate_", cr * 2.0, &[cr, cr])],
        ),
        maxed_artifact(
            "max-a-plume",
            "SetA",
            SlotKey::Plume,
            StatKey::Atk,
            vec![substat("critRate_", cr * 5.0, &[cr; 5])],
        ),
        maxed_artifact(
            "max-a-sands",
            "SetA",
            SlotKey::Sands,
            StatKey::AtkPercent,
            vec![substat("critRate_", cr * 5.0, &[cr; 5])],
        ),
        maxed_artifact(
            "max-a-goblet",
            "SetA",
            SlotKey::Goblet,
            StatKey::PyroDamageBonus,
            vec![substat("critRate_", cr * 5.0, &[cr; 5])],
        ),
        maxed_artifact(
            "max-b-circlet",
            "SetB",
            SlotKey::Circlet,
            StatKey::CritRate,
            vec![substat("critDMG_", cd * 3.0, &[cd; 3])],
        ),
        maxed_artifact(
            "max-a-circlet",
            "SetA",
            SlotKey::Circlet,
            StatKey::CritRate,
            vec![substat("critDMG_", cd, &[cd])],
        ),
    ];
    let mut candidate = artifact(
        "candidate-b-flower",
        "SetB",
        SlotKey::Flower,
        5,
        16,
        StatKey::Hp,
        vec![
            substat("critRate_", cr * 3.0, &[cr; 3]),
            substat("critDMG_", cd * 3.0, &[cd; 3]),
            substat("hp_", hp, &[hp]),
            substat("atk_", atk, &[atk]),
        ],
    );
    candidate.locked = false;
    let distribution = substat_distribution(&candidate, &engine).expect("distribution");
    assert_close(probability_sum(&distribution), 1.0, 1e-9);
    // Compute baseline by enumerating all five-slot maxed combinations.
    let baseline = {
        let mut best: Option<f64> = None;
        fn recurse(
            slot_index: usize,
            target: &BuildTarget,
            maxed: &[Artifact],
            chosen: &mut Vec<Artifact>,
            engine: &ScoringEngine,
            best: &mut Option<f64>,
        ) {
            if slot_index == SlotKey::ALL.len() {
                let Ok(score) = engine.score_set(chosen, target) else {
                    return;
                };
                if !score.set_constraint_satisfied {
                    return;
                }
                *best = Some(best.map_or(score.normalized_score, |current| {
                    current.max(score.normalized_score)
                }));
                return;
            }
            let slot = SlotKey::ALL[slot_index];
            for artifact in maxed.iter().filter(|artifact| artifact.slot == slot) {
                chosen.push(artifact.clone());
                recurse(slot_index + 1, target, maxed, chosen, engine, best);
                chosen.pop();
            }
        }
        recurse(0, &target, &maxed, &mut Vec::new(), &engine, &mut best);
        best.expect("baseline solved")
    };
    let mut brute_probability = 0.0;
    let mut brute_expected = 0.0;
    for outcome in &distribution.outcomes {
        let mut final_artifact = candidate.clone();
        final_artifact.level = 20;
        final_artifact.substats = outcome.substats.clone();
        let forced = forced_best_score(&engine, &target, &maxed, &final_artifact)
            .expect("forced set feasible");
        let delta = forced - baseline;
        if delta > 1e-9 {
            brute_probability += outcome.probability;
            brute_expected += outcome.probability * delta;
        }
    }
    assert!(
        brute_probability > 0.0,
        "fixture should make the candidate beat the baseline after off-piece rearrangement"
    );
    let enhancer =
        EnhanceEngine::new(engine.clone(), EnhanceConfig::default()).expect("enhance engine");
    let analysis = enhancer
        .analyze(
            &{
                let mut inventory = maxed.clone();
                inventory.push(candidate.clone());
                inventory
            },
            &[target.clone()],
            &BTreeSet::new(),
        )
        .expect("analysis");
    assert!(!analysis.cancelled);
    assert_eq!(analysis.targets.len(), 1);
    assert!(analysis.targets[0].baseline_available);
    assert_close(
        analysis.targets[0].baseline_score.expect("baseline"),
        baseline,
        1e-6,
    );
    let candidate_row = analysis
        .candidates
        .iter()
        .find(|row| row.artifact_id == candidate.id)
        .expect("candidate recommended");
    let prediction = candidate_row
        .predictions
        .iter()
        .find(|prediction| prediction.target_id == target.target_id)
        .expect("target prediction");
    let probability = prediction.improvement_probability.expect("probability");
    let expected = prediction.expected_positive_gain.expect("expected gain");
    assert_close(probability, brute_probability, 2e-3);
    assert_close(expected, brute_expected, 2e-3);
    assert_eq!(prediction.next_checkpoint, 20);
    assert!(
        prediction.threshold_slot_score.is_finite(),
        "threshold slot score should be reported"
    );
}

#[test]
fn starter_scenario_reports_probability_without_fake_gain_and_exclusions_sync() {
    let engine = scoring();
    let cr = tier(&engine, "critRate_");
    let cd = tier(&engine, "critDMG_");
    let hp = tier(&engine, "hp_");
    let atk = tier(&engine, "atk_");
    let target = target_for("starter", "HuTao", SetConstraint::Any, None, None);
    let candidate = artifact(
        "starter-candidate",
        "GladiatorsFinale",
        SlotKey::Flower,
        5,
        0,
        StatKey::Hp,
        vec![
            substat("critRate_", cr, &[cr]),
            substat("critDMG_", cd, &[cd]),
            substat("atk_", atk, &[atk]),
            substat("hp_", hp, &[hp]),
        ],
    );
    let second_candidate = artifact(
        "second-candidate",
        "GladiatorsFinale",
        SlotKey::Plume,
        5,
        0,
        StatKey::Atk,
        vec![
            substat("critRate_", cr, &[cr]),
            substat("critDMG_", cd, &[cd]),
            substat("atk_", atk, &[atk]),
            substat("def_", hp, &[hp]),
        ],
    );
    let enhancer =
        EnhanceEngine::new(engine.clone(), EnhanceConfig::default()).expect("enhance engine");
    let inventory = vec![candidate.clone(), second_candidate.clone()];
    let analysis = enhancer
        .analyze(&inventory, &[target.clone()], &BTreeSet::new())
        .expect("starter analysis");
    assert_eq!(analysis.targets.len(), 1);
    assert!(!analysis.targets[0].baseline_available);
    assert!(analysis.targets[0].baseline_score.is_none());
    assert_eq!(analysis.candidates.len(), 2);
    for row in &analysis.candidates {
        let prediction = row.predictions.first().expect("prediction");
        assert!(!prediction.baseline_available);
        assert!(prediction.improvement_probability.is_none());
        assert!(prediction.expected_positive_gain.is_none());
        let starter = prediction.starter_probability.expect("starter probability");
        assert!((0.0..=1.0).contains(&starter));
        assert_eq!(prediction.next_checkpoint, 4);
    }
    // Both candidate slots are accepted mains; merged display lists them as
    // applicable while "remove from round" hides the artifact across targets.
    let excluded: BTreeSet<ArtifactId> = [candidate.id.clone()].into_iter().collect();
    let excluded_analysis = enhancer
        .analyze(&inventory, &[target.clone()], &excluded)
        .expect("excluded analysis");
    assert_eq!(excluded_analysis.excluded_count, 1);
    assert_eq!(excluded_analysis.candidates.len(), 1);
    assert!(
        excluded_analysis
            .candidates
            .iter()
            .all(|row| row.artifact_id != candidate.id)
    );

    let query = EnhanceQuery {
        target_id: None,
        sort: EnhanceSort::Probability,
        excluded_ids: excluded.clone(),
        page: 0,
        page_size: 1,
    };
    let page = analysis.query(&query);
    assert_eq!(page.excluded_count, 1);
    assert_eq!(page.total, 1);
    assert_eq!(page.page, 0);
    assert_eq!(page.page_count, 1);
    assert_eq!(page.candidates.len(), 1);
    let restored = analysis.query(&EnhanceQuery {
        excluded_ids: BTreeSet::new(),
        ..query.clone()
    });
    assert_eq!(restored.excluded_count, 0);
    assert_eq!(restored.total, 2);
    assert!(
        restored
            .candidates
            .iter()
            .all(|row| !row.artifact_id.as_str().is_empty())
    );
    assert!(!candidate.locked && !second_candidate.locked);
}

#[test]
fn missing_rolls_prediction_reports_conservative_bounds() {
    let engine = scoring();
    let target = target_for("missing-rolls", "HuTao", SetConstraint::Any, None, None);
    let mut candidate = artifact(
        "imported-no-rolls",
        "GladiatorsFinale",
        SlotKey::Flower,
        5,
        12,
        StatKey::Hp,
        vec![
            ArtifactSubstat {
                key: StatKey::CritRate,
                value: 6.6,
                initial_value: None,
                rolls: Vec::new(),
            },
            ArtifactSubstat {
                key: StatKey::CritDamage,
                value: 12.4,
                initial_value: None,
                rolls: Vec::new(),
            },
            ArtifactSubstat {
                key: StatKey::AtkPercent,
                value: 4.7,
                initial_value: None,
                rolls: Vec::new(),
            },
        ],
    );
    candidate.unactivated_substats = vec![ArtifactSubstat {
        key: StatKey::ElementalMastery,
        value: 16.32,
        initial_value: None,
        rolls: Vec::new(),
    }];
    let distribution = substat_distribution(&candidate, &engine).expect("distribution");
    assert!(distribution.missing_rolls);
    assert!(!distribution.unknown_fourth);
    let enhancer = EnhanceEngine::new(engine, EnhanceConfig::default()).expect("engine");
    let analysis = enhancer
        .analyze(&[candidate], &[target], &BTreeSet::new())
        .expect("analysis");
    let row = analysis.candidates.first().expect("candidate");
    let prediction = row.predictions.first().expect("prediction");
    let bounds = prediction.bounds.as_ref().expect("missing roll bounds");
    assert!(bounds.min_slot_score <= bounds.max_slot_score);
    assert!(bounds.probability_lower <= bounds.probability_upper);
    assert!(bounds.expected_gain_lower <= bounds.expected_gain_upper);
    assert!(bounds.probability_lower <= 1.0 + 1e-9);
    if let Some(probability) = prediction.starter_probability {
        assert!(probability + 1e-9 >= bounds.probability_lower);
        assert!(probability <= bounds.probability_upper + 1e-9);
    }
}

struct CancellingToken {
    calls: AtomicUsize,
    cancel_after: usize,
}

impl CancellationToken for CancellingToken {
    fn is_cancelled(&self) -> bool {
        self.calls.fetch_add(1, Ordering::Relaxed) + 1 >= self.cancel_after
    }
}

#[test]
fn cancellation_token_stops_analysis() {
    let engine = scoring();
    let target = target_for("cancel", "HuTao", SetConstraint::Any, None, None);
    let candidate = artifact(
        "cancel-candidate",
        "GladiatorsFinale",
        SlotKey::Flower,
        5,
        0,
        StatKey::Hp,
        vec![
            substat("critRate_", 3.11, &[3.11]),
            substat("critDMG_", 6.22, &[6.22]),
            substat("hp_", 4.66, &[4.66]),
        ],
    );
    let enhancer = EnhanceEngine::new(engine, EnhanceConfig::default()).expect("engine");
    let cancelled = AtomicBool::new(true);
    let analysis = enhancer
        .analyze_with_cancel(
            &[candidate.clone()],
            &[target.clone()],
            &BTreeSet::new(),
            Some(&cancelled),
        )
        .expect("cancelled");
    assert!(analysis.cancelled);
    assert!(analysis.candidates.is_empty());

    let token = CancellingToken {
        calls: AtomicUsize::new(0),
        cancel_after: 1,
    };
    let analysis = enhancer
        .analyze_with_cancel(&[candidate], &[target], &BTreeSet::new(), Some(&token))
        .expect("mid cancellation");
    assert!(analysis.cancelled);
}

fn synthetic_target(
    id: &str,
    character: &str,
    constraint: SetConstraint,
    cap: Option<f64>,
    er_min: Option<f64>,
) -> BuildTarget {
    let mut target = crit_target(id);
    target.character_key = CharacterKey::from_key(character).expect("character");
    target.set_constraint = constraint;
    target.crit_rate_cap = cap;
    target.energy_recharge_min = er_min;
    target
}

fn synthetic_stat_pool(main: StatKey, four_lines: bool, variant: usize) -> Vec<StatKey> {
    let all = [
        StatKey::CritRate,
        StatKey::CritDamage,
        StatKey::HpPercent,
        StatKey::AtkPercent,
        StatKey::ElementalMastery,
        StatKey::EnergyRecharge,
        StatKey::DefPercent,
    ];
    let filtered: Vec<StatKey> = all.into_iter().filter(|stat| *stat != main).collect();
    let start = variant % filtered.len();
    filtered
        .into_iter()
        .cycle()
        .skip(start)
        .take(if four_lines { 4 } else { 3 })
        .collect()
}

fn synthetic_inventory(engine: &ScoringEngine, total_unmaxed: usize) -> Vec<Artifact> {
    let sets = ["SetA", "SetB", "SetC"];
    let slots = [
        (SlotKey::Flower, "hp"),
        (SlotKey::Plume, "atk"),
        (SlotKey::Sands, "enerRech_"),
        (SlotKey::Goblet, "pyro_dmg_"),
        (SlotKey::Circlet, "critRate_"),
    ];
    let mut artifacts = Vec::new();
    let mut counter = 0_usize;
    // Realistic max-level pieces: every line has an initial roll and the five
    // enhancement rolls are distributed with a deterministic bias so baseline
    // slots have ordinary, beatable quality instead of perfect 30-roll items.
    for slot_index in 0..5 {
        let (slot, main) = slots[slot_index];
        for (set_index, set) in sets.iter().enumerate() {
            let main_key = stat_key(main);
            let stats = synthetic_stat_pool(main_key, true, slot_index + set_index);
            let mut substats = Vec::new();
            for (position, key) in stats.iter().enumerate() {
                let tier_max = tier(engine, key.as_key());
                let count = if position == 0 {
                    3
                } else if position <= 2 {
                    2
                } else {
                    2
                };
                let rolls = vec![tier_max; count];
                substats.push(ArtifactSubstat {
                    key: *key,
                    value: tier_max * f64::from(u32::try_from(rolls.len()).unwrap_or(1)),
                    initial_value: Some(tier_max),
                    rolls,
                });
            }
            counter += 1;
            artifacts.push(maxed_artifact(
                &format!("maxed-{counter}"),
                set,
                slot,
                main_key,
                substats,
            ));
        }
    }
    let mut seed = 0x5eed_1234_u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    let high_priority = [
        StatKey::CritRate,
        StatKey::CritDamage,
        StatKey::AtkPercent,
        StatKey::ElementalMastery,
        StatKey::HpPercent,
        StatKey::EnergyRecharge,
        StatKey::DefPercent,
    ];
    for index in 0..total_unmaxed {
        let (slot, main) = slots[next() % slots.len()];
        let main_key = stat_key(main);
        let set = sets[next() % sets.len()];
        let four_lines = index % 2 == 0;
        let level = if four_lines {
            u8::try_from((next() % 5) * 4).unwrap_or(0)
        } else {
            0
        };
        let rarity = if index % 7 == 0 { 4 } else { 5 };
        let level = if rarity == 4 { level.min(12) } else { level };
        let used = u8::from(rarity == 5) * (level / 4) + u8::from(rarity == 4) * (level / 4).min(4);
        let line_count = if four_lines { 4 } else { 3 };
        let filtered: Vec<StatKey> = high_priority
            .into_iter()
            .filter(|key| *key != main_key)
            .collect();
        let rotation = next() % 2;
        let stats: Vec<StatKey> = filtered
            .into_iter()
            .cycle()
            .skip(rotation)
            .take(line_count)
            .collect();
        let mut substats = Vec::new();
        for (position, key) in stats.iter().enumerate() {
            let tier_max = tier(engine, key.as_key());
            let extra = if position == 0 {
                usize::from(used)
            } else if position == 1 {
                usize::from(used.saturating_sub(2))
            } else {
                0
            };
            let rolls = vec![tier_max; 1 + extra];
            substats.push(ArtifactSubstat {
                key: *key,
                value: tier_max * f64::from(u32::try_from(rolls.len()).unwrap_or(1)),
                initial_value: Some(tier_max),
                rolls,
            });
        }
        let mut artifact = artifact(
            &format!("synthetic-{index}"),
            set,
            slot,
            rarity,
            level,
            main_key,
            substats,
        );
        if !four_lines && index % 4 != 0 {
            let active: BTreeSet<StatKey> = artifact.substats.iter().map(|item| item.key).collect();
            if let Some(pending) = [
                StatKey::ElementalMastery,
                StatKey::DefPercent,
                StatKey::HpPercent,
                StatKey::AtkPercent,
                StatKey::EnergyRecharge,
            ]
            .into_iter()
            .find(|key| *key != main_key && !active.contains(key))
            {
                artifact.unactivated_substats = vec![ArtifactSubstat {
                    key: pending,
                    value: 0.0,
                    initial_value: None,
                    rolls: Vec::new(),
                }];
            }
        }
        artifacts.push(artifact);
    }
    artifacts
}

fn brute_baseline_score(
    engine: &ScoringEngine,
    target: &BuildTarget,
    maxed: &[Artifact],
) -> Option<f64> {
    fn recurse(
        slot_index: usize,
        target: &BuildTarget,
        maxed: &[Artifact],
        chosen: &mut Vec<Artifact>,
        engine: &ScoringEngine,
        best: &mut Option<f64>,
    ) {
        if slot_index == SlotKey::ALL.len() {
            let Ok(score) = engine.score_set(chosen, target) else {
                return;
            };
            if !score.set_constraint_satisfied {
                return;
            }
            if target.energy_recharge_min.is_some() && !score.meets_energy_recharge_min {
                return;
            }
            *best = Some(best.map_or(score.normalized_score, |current| {
                current.max(score.normalized_score)
            }));
            return;
        }
        let slot = SlotKey::ALL[slot_index];
        for artifact in maxed.iter().filter(|artifact| artifact.slot == slot) {
            chosen.push(artifact.clone());
            recurse(slot_index + 1, target, maxed, chosen, engine, best);
            chosen.pop();
        }
    }
    let mut best = None;
    recurse(0, target, maxed, &mut Vec::new(), engine, &mut best);
    best
}

#[test]
fn prediction_matches_brute_force_for_er_floor_and_crit_cap_paths() {
    let engine = scoring();
    let slots = [
        (SlotKey::Flower, StatKey::Hp),
        (SlotKey::Plume, StatKey::Atk),
        (SlotKey::Sands, StatKey::EnergyRecharge),
        (SlotKey::Goblet, StatKey::PyroDamageBonus),
        (SlotKey::Circlet, StatKey::CritRate),
    ];
    let cr = tier(&engine, "critRate_");
    let cd = tier(&engine, "critDMG_");
    let er_tiers = engine
        .substat_reference(Rarity::Five, StatKey::EnergyRecharge)
        .expect("ER tiers")
        .tiers
        .clone();
    let er_main = engine
        .main_stat_value(SlotKey::Sands, Rarity::Five, 20, StatKey::EnergyRecharge)
        .expect("ER sands main");
    let mut maxed = Vec::new();
    for (slot, main) in slots {
        let substats = match slot {
            SlotKey::Flower => vec![substat("enerRech_", er_tiers[3], &[er_tiers[3]])],
            SlotKey::Plume => vec![substat("critRate_", cr, &[cr])],
            SlotKey::Sands => vec![substat("critRate_", cr, &[cr])],
            SlotKey::Goblet => vec![substat("critRate_", cr, &[cr])],
            SlotKey::Circlet => vec![substat("critDMG_", cd, &[cd])],
        };
        maxed.push(maxed_artifact(
            &format!("maxed-{}", slot.as_key()),
            "GladiatorsFinale",
            slot,
            main,
            substats,
        ));
    }
    let candidate = artifact(
        "path-candidate",
        "GladiatorsFinale",
        SlotKey::Flower,
        5,
        16,
        StatKey::Hp,
        vec![
            substat("critRate_", cr * 3.0, &[cr; 3]),
            substat("critDMG_", cd * 3.0, &[cd; 3]),
            substat("enerRech_", er_tiers[0], &[er_tiers[0]]),
            substat("hp_", tier(&engine, "hp_"), &[tier(&engine, "hp_")]),
        ],
    );
    let er_target = target_for(
        "er-floor",
        "HuTao",
        SetConstraint::Any,
        None,
        Some(er_main + 5.5),
    );
    let cap_target = target_for(
        "crit-cap",
        "Xiangling",
        SetConstraint::Any,
        Some(40.0),
        None,
    );
    let distribution = substat_distribution(&candidate, &engine).expect("distribution");
    let enhancer = EnhanceEngine::new(engine.clone(), EnhanceConfig::default()).expect("engine");
    let mut inventory = maxed.clone();
    inventory.push(candidate.clone());
    let analysis = enhancer
        .analyze(
            &inventory,
            &[er_target.clone(), cap_target.clone()],
            &BTreeSet::new(),
        )
        .expect("analysis");
    assert_eq!(analysis.targets.len(), 2);
    let row = analysis
        .candidates
        .iter()
        .find(|row| row.artifact_id == candidate.id)
        .expect("candidate recommended");
    for target in [er_target, cap_target] {
        let baseline = brute_baseline_score(&engine, &target, &maxed).expect("baseline");
        let mut brute_probability = 0.0;
        let mut brute_expected = 0.0;
        for outcome in &distribution.outcomes {
            let mut final_artifact = candidate.clone();
            final_artifact.level = 20;
            final_artifact.substats = outcome.substats.clone();
            let Some(forced) = forced_best_score(&engine, &target, &maxed, &final_artifact) else {
                continue;
            };
            let delta = forced - baseline;
            if delta > 1e-9 {
                brute_probability += outcome.probability;
                brute_expected += outcome.probability * delta;
            }
        }
        assert!(
            brute_probability > 0.0,
            "target {} should have positive outcomes",
            target.target_id
        );
        let prediction = row
            .predictions
            .iter()
            .find(|prediction| prediction.target_id == target.target_id)
            .expect("prediction row");
        assert_close(
            prediction.expected_positive_gain.expect("gain"),
            brute_expected,
            2e-3,
        );
        // The ER path can reject outcomes that fail the floor; the effect path
        // can scale crit-rate contributions down to the cap.
        assert_close(
            prediction.improvement_probability.expect("probability"),
            brute_probability,
            2e-3,
        );
        assert!(prediction.expected_positive_gain.expect("gain") <= prediction.max_gain + 1e-6);
    }
}

#[test]
fn synthetic_2500_inventory_analyzes_quickly_and_is_deterministic() {
    let engine = scoring();
    let inventory = synthetic_inventory(&engine, 2500);
    assert_eq!(inventory.len(), 2500 + 15);
    let targets = vec![
        synthetic_target(
            "t-four",
            "HuTao",
            SetConstraint::FourPiece {
                set_key: set_key("SetA"),
            },
            Some(100.0),
            None,
        ),
        synthetic_target(
            "t-two",
            "Xiangling",
            SetConstraint::TwoPlusTwo {
                first: set_key("SetA"),
                second: set_key("SetB"),
            },
            Some(100.0),
            None,
        ),
        synthetic_target(
            "t-any-er",
            "RaidenShogun",
            SetConstraint::Any,
            Some(100.0),
            Some(50.0),
        ),
    ];
    let enhancer = EnhanceEngine::new(engine, EnhanceConfig::default()).expect("engine");
    let excluded = BTreeSet::new();
    let started = Instant::now();
    let analysis = enhancer
        .analyze(&inventory, &targets, &excluded)
        .expect("synthetic analysis");
    let elapsed = started.elapsed();
    eprintln!(
        "artifact enhance benchmark: 2500 artifacts, targets={}, elapsed={}ms, candidates={}, excluded={}",
        targets.len(),
        elapsed.as_millis(),
        analysis.candidates.len(),
        analysis.excluded_count
    );
    assert!(!analysis.cancelled);
    assert!(!analysis.candidates.is_empty());
    assert!(analysis.candidates.iter().all(|candidate| {
        candidate.predictions.iter().all(|prediction| {
            prediction
                .improvement_probability
                .is_some_and(|value| (0.0..=1.0).contains(&value))
                && prediction
                    .expected_positive_gain
                    .is_some_and(|value| value >= 0.0)
        })
    }));
    assert!(elapsed.as_millis() < 15_000, "elapsed={elapsed:?}");
    let second = enhancer
        .analyze(&inventory, &targets, &excluded)
        .expect("second analysis");
    assert_eq!(analysis.candidates.len(), second.candidates.len());
    if let (Some(left), Some(right)) = (analysis.candidates.first(), second.candidates.first()) {
        assert_eq!(left.artifact_id, right.artifact_id);
        assert_close(left.primary_probability, right.primary_probability, 1e-12);
    }
}
