#![expect(
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "test fixtures and multi-assertion scenarios fail fast with their context"
)]

use std::{
    cell::RefCell,
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use genshin_data::{
    entities::Rarity,
    keys::{CharacterKey, SlotKey, StatKey},
};

use super::*;
use crate::{
    builds::MainStatWeight,
    config::{AllocationPolicy, EquipmentPolicy, ScenarioPolicy},
    scoring::ScoringEngine,
    test_support::{artifact, crit_target, set_key, stat_key, substat},
};

fn engine() -> ScoringEngine {
    ScoringEngine::baseline().expect("baseline scoring engine")
}

fn character(name: &str) -> CharacterKey {
    CharacterKey::from_key(name).expect("valid character key")
}

fn tier(engine: &ScoringEngine, stat: &str) -> f64 {
    engine
        .substat_reference(Rarity::Five, stat_key(stat))
        .expect("five-star substat tier")
        .max
}

fn piece(
    engine: &ScoringEngine,
    id: &str,
    set: &str,
    slot: SlotKey,
    main: StatKey,
    stats: &[(&str, f64)],
) -> Artifact {
    let substats = stats
        .iter()
        .map(|&(key, rolls)| substat(key, tier(engine, key) * rolls, &[]))
        .collect();
    artifact(id, set, slot, 5, 20, main, substats)
}

fn slot_main(slot: SlotKey) -> StatKey {
    match slot {
        SlotKey::Flower => StatKey::Hp,
        SlotKey::Plume => StatKey::Atk,
        SlotKey::Sands => StatKey::AtkPercent,
        SlotKey::Goblet => StatKey::PyroDamageBonus,
        SlotKey::Circlet => StatKey::CritRate,
    }
}

fn crit_piece(
    engine: &ScoringEngine,
    id: &str,
    set: &str,
    slot: SlotKey,
    crit_rolls: f64,
    location: Option<&str>,
) -> Artifact {
    let mut artifact = piece(
        engine,
        id,
        set,
        slot,
        slot_main(slot),
        &[("critRate_", crit_rolls)],
    );
    artifact.location = location.map(character);
    artifact
}

fn tiered_inventory(engine: &ScoringEngine) -> Vec<Artifact> {
    let mut inventory = Vec::new();
    for (slot_index, slot) in SlotKey::ALL.iter().enumerate() {
        inventory.push(crit_piece(
            engine,
            &format!("owner-{slot_index}"),
            "GladiatorsFinale",
            *slot,
            6.0,
            Some("Owner"),
        ));
        inventory.push(crit_piece(
            engine,
            &format!("tier1-{slot_index}"),
            "GladiatorsFinale",
            *slot,
            4.0,
            None,
        ));
        inventory.push(crit_piece(
            engine,
            &format!("tier2-{slot_index}"),
            "GladiatorsFinale",
            *slot,
            2.0,
            None,
        ));
    }
    inventory
}

fn policy(equipment: EquipmentPolicy, allocation: AllocationPolicy) -> ScenarioPolicy {
    ScenarioPolicy {
        equipment,
        allocation,
    }
}

fn demand(id: &str, character_name: &str, priority: u32) -> BuildTarget {
    let mut target = crit_target(id);
    target.character_key = character(character_name);
    target.priority = priority;
    target
}

fn request(demands: Vec<BuildTarget>, policy: ScenarioPolicy) -> OptimizationRequest {
    OptimizationRequest {
        demands,
        scenarios: Vec::new(),
        policy,
        objective: OptimizationObjective::WeightedRolls,
        reserved_ids: BTreeSet::new(),
    }
}

fn assert_close(left: f64, right: f64) {
    assert!(
        (left - right).abs() <= 1e-6,
        "expected {left} to be close to {right}"
    );
}

fn solved_build<'a>(result: &'a OptimizationResult, target_id: &str) -> &'a OptimizedBuild {
    let solution = result
        .demands
        .iter()
        .find(|solution| solution.target_id == target_id)
        .expect("demand solution");
    match &solution.outcome {
        DemandOutcome::Solved { build } => build,
        other => panic!("expected solved demand {target_id}, got {other:?}"),
    }
}

fn assert_build_matches_engine(
    inventory: &[Artifact],
    target: &BuildTarget,
    build: &OptimizedBuild,
) {
    let scoring = engine();
    assert_eq!(build.assignments.len(), 5);
    let mut slots = BTreeSet::new();
    let mut selected = Vec::with_capacity(5);
    for assignment in &build.assignments {
        assert!(slots.insert(assignment.slot));
        let artifact = inventory
            .iter()
            .find(|artifact| artifact.id == assignment.artifact_id)
            .expect("selected artifact in inventory");
        assert_eq!(artifact.slot, assignment.slot);
        assert_eq!(artifact.set_key, assignment.set_key);
        selected.push(artifact.clone());
    }
    let set_score = scoring
        .score_set(&selected, target)
        .expect("selected build scores");
    assert_close(build.weighted_rolls, set_score.weighted_rolls);
    assert_close(build.normalized_score, set_score.normalized_score);
    assert_close(build.crit_rate_total, set_score.crit_rate_total);
    assert_close(build.crit_rate_counted, set_score.crit_rate_counted);
    assert_close(build.crit_rate_excess, set_score.crit_rate_excess);
    assert_eq!(build.crit_rate_capped, set_score.crit_rate_capped);
    assert_close(build.energy_recharge_total, set_score.energy_recharge_total);
    assert_close(
        build.energy_recharge_shortfall,
        set_score.energy_recharge_shortfall,
    );
    assert_eq!(
        build.meets_energy_recharge_min,
        set_score.meets_energy_recharge_min
    );
    assert!(set_score.set_constraint_satisfied);
    for (set, count) in &set_score.set_counts {
        assert_eq!(build.set_counts.get(set), Some(count));
    }
    let baseline_weighted = build.baseline_weighted_rolls;
    let baseline_normalized = build.baseline_normalized_score;
    assert_close(
        build.delta_weighted_rolls,
        build.weighted_rolls - baseline_weighted,
    );
    assert_close(
        build.delta_normalized_score,
        build.normalized_score - baseline_normalized,
    );
}

fn brute_force_best(
    inventory: &[Artifact],
    target: &BuildTarget,
    objective: OptimizationObjective,
) -> Option<f64> {
    let scoring = engine();
    let mut groups: Vec<Vec<&Artifact>> = Vec::new();
    for slot in SlotKey::ALL {
        group_slot(inventory, target, *slot, &mut groups);
    }
    if groups.len() != 5 || groups.iter().any(Vec::is_empty) {
        return None;
    }
    let mut chosen = Vec::with_capacity(5);
    let mut best: Option<f64> = None;
    recurse_bruteforce(
        &groups,
        0,
        &mut chosen,
        &scoring,
        target,
        objective,
        &mut best,
    );
    best
}

fn group_slot<'a>(
    inventory: &'a [Artifact],
    target: &BuildTarget,
    slot: SlotKey,
    groups: &mut Vec<Vec<&'a Artifact>>,
) {
    let candidates: Vec<&Artifact> = inventory
        .iter()
        .filter(|artifact| artifact.slot == slot)
        .filter(|artifact| target.main_stat_weight(slot, artifact.main_stat) > 0)
        .collect();
    groups.push(candidates);
}

fn recurse_bruteforce(
    groups: &[Vec<&Artifact>],
    depth: usize,
    chosen: &mut Vec<Artifact>,
    scoring: &ScoringEngine,
    target: &BuildTarget,
    objective: OptimizationObjective,
    best: &mut Option<f64>,
) {
    if depth == groups.len() {
        if let Ok(score) = scoring.score_set(chosen, target)
            && score.set_constraint_satisfied
            && score.meets_energy_recharge_min
        {
            let value = match objective {
                OptimizationObjective::WeightedRolls => score.weighted_rolls,
                OptimizationObjective::NormalizedScore => score.normalized_score,
            };
            if best.is_none_or(|current| value > current + 1e-9) {
                *best = Some(value);
            }
        }
        return;
    }
    for artifact in &groups[depth] {
        chosen.push((*artifact).clone());
        recurse_bruteforce(groups, depth + 1, chosen, scoring, target, objective, best);
        chosen.pop();
    }
}

struct ExhaustiveVariant {
    constraint: SetConstraint,
    objective: OptimizationObjective,
    cap: Option<f64>,
    floor: Option<f64>,
}

#[test]
fn exhaustive_small_pool_matches_set_caps_floor_and_objectives() {
    let scoring = engine();
    let set_a = "GladiatorsFinale";
    let set_b = "EmblemOfSeveredFate";
    let set_c = "CrimsonWitchOfFlames";
    let mut inventory = Vec::new();
    for (slot_index, slot) in SlotKey::ALL.iter().enumerate() {
        for (variant, set) in [(0_u32, set_a), (1, set_b), (2, set_c)] {
            let stats: Vec<(&str, f64)> = match (slot_index + variant as usize) % 4 {
                0 => vec![("critRate_", 4.0 + f64::from(variant)), ("critDMG_", 2.0)],
                1 => vec![("critDMG_", 5.0), ("atk_", 2.0)],
                2 => vec![("critRate_", 3.0), ("enerRech_", 3.0 + f64::from(variant))],
                _ => vec![("atk_", 4.0), ("enerRech_", 2.0)],
            };
            inventory.push(piece(
                &scoring,
                &format!("art-{slot_index}-{variant}"),
                set,
                *slot,
                slot_main(*slot),
                &stats,
            ));
        }
    }
    // Add a rejected wrong-main goblet with tempting rolls.
    inventory.push(piece(
        &scoring,
        "wrong-goblet",
        set_a,
        SlotKey::Goblet,
        StatKey::HydroDamageBonus,
        &[("critRate_", 9.0), ("critDMG_", 9.0)],
    ));

    let variants = [
        ExhaustiveVariant {
            constraint: SetConstraint::Any,
            objective: OptimizationObjective::WeightedRolls,
            cap: None,
            floor: None,
        },
        ExhaustiveVariant {
            constraint: SetConstraint::FourPiece {
                set_key: set_key(set_a),
            },
            objective: OptimizationObjective::WeightedRolls,
            cap: None,
            floor: None,
        },
        ExhaustiveVariant {
            constraint: SetConstraint::TwoPlusTwo {
                first: set_key(set_a),
                second: set_key(set_b),
            },
            objective: OptimizationObjective::NormalizedScore,
            cap: None,
            floor: None,
        },
        ExhaustiveVariant {
            constraint: SetConstraint::Any,
            objective: OptimizationObjective::NormalizedScore,
            cap: Some(30.0),
            floor: None,
        },
        ExhaustiveVariant {
            constraint: SetConstraint::Any,
            objective: OptimizationObjective::WeightedRolls,
            cap: Some(25.0),
            floor: Some(20.0),
        },
        ExhaustiveVariant {
            constraint: SetConstraint::FourPiece {
                set_key: set_key(set_a),
            },
            objective: OptimizationObjective::NormalizedScore,
            cap: Some(40.0),
            floor: Some(15.0),
        },
    ];
    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");
    for (index, variant) in variants.iter().enumerate() {
        let mut target = crit_target(&format!("exhaustive-{index}"));
        target.set_constraint = variant.constraint.clone();
        target.crit_rate_cap = variant.cap;
        target.energy_recharge_min = variant.floor;
        let request = OptimizationRequest {
            demands: vec![target.clone()],
            scenarios: Vec::new(),
            policy: policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            objective: variant.objective,
            reserved_ids: BTreeSet::new(),
        };
        let result = optimizer
            .solve(&inventory, &request)
            .expect("optimizer solve");
        let build = solved_build(&result, &target.target_id);
        assert_build_matches_engine(&inventory, &target, build);
        let optimized_value = match variant.objective {
            OptimizationObjective::WeightedRolls => build.weighted_rolls,
            OptimizationObjective::NormalizedScore => build.normalized_score,
        };
        let expected =
            brute_force_best(&inventory, &target, variant.objective).expect("brute force optimum");
        assert_close(optimized_value, expected);
        if variant.cap.is_some() {
            assert!(build.crit_rate_capped);
        }
        for assignment in &build.assignments {
            assert_ne!(
                assignment.artifact_id.as_str(),
                "wrong-goblet",
                "main-stat gate must reject unaccepted goblets"
            );
        }
    }
}

#[test]
fn set_constraints_pick_four_piece_two_plus_two_and_any_off_pieces() {
    let scoring = engine();
    let set_a = "GladiatorsFinale";
    let set_b = "EmblemOfSeveredFate";
    let mut inventory = Vec::new();
    for (index, slot) in SlotKey::ALL.iter().enumerate() {
        let rolls = [5.0, 4.0, 3.0, 2.0, 1.0][index];
        inventory.push(crit_piece(
            &scoring,
            &format!("a-{index}"),
            set_a,
            *slot,
            rolls,
            None,
        ));
    }
    inventory.push(crit_piece(
        &scoring,
        "b-goblet",
        set_b,
        SlotKey::Goblet,
        6.0,
        None,
    ));
    inventory.push(crit_piece(
        &scoring,
        "b-circlet",
        set_b,
        SlotKey::Circlet,
        7.0,
        None,
    ));
    inventory.push(crit_piece(
        &scoring,
        "c-sands",
        "CrimsonWitchOfFlames",
        SlotKey::Sands,
        8.0,
        None,
    ));

    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");

    let mut four = crit_target("four-piece");
    four.set_constraint = SetConstraint::FourPiece {
        set_key: set_key(set_a),
    };
    let result = optimizer
        .solve(
            &inventory,
            &request(
                vec![four.clone()],
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
        )
        .expect("four-piece solve");
    let build = solved_build(&result, "four-piece");
    assert_build_matches_engine(&inventory, &four, build);
    assert_eq!(build.set_counts.get(&set_key(set_a)), Some(&4));
    assert_eq!(build.set_counts.get(&set_key(set_b)), Some(&1));
    assert!(
        build
            .assignments
            .iter()
            .any(|assignment| assignment.artifact_id.as_str() == "b-circlet")
    );

    let mut two_plus_two = crit_target("two-plus-two");
    two_plus_two.set_constraint = SetConstraint::TwoPlusTwo {
        first: set_key(set_a),
        second: set_key(set_b),
    };
    let result = optimizer
        .solve(
            &inventory,
            &request(
                vec![two_plus_two.clone()],
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
        )
        .expect("two-plus-two solve");
    let build = solved_build(&result, "two-plus-two");
    assert_build_matches_engine(&inventory, &two_plus_two, build);
    assert!(build.set_counts.get(&set_key(set_a)).copied().unwrap_or(0) >= 2);
    assert!(build.set_counts.get(&set_key(set_b)).copied().unwrap_or(0) >= 2);
    assert!(
        build
            .assignments
            .iter()
            .any(|assignment| assignment.artifact_id.as_str() == "c-sands")
    );

    let any = crit_target("any-set");
    let result = optimizer
        .solve(
            &inventory,
            &request(
                vec![any.clone()],
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
        )
        .expect("any-set solve");
    let build = solved_build(&result, "any-set");
    assert_build_matches_engine(&inventory, &any, build);
    assert!(
        build
            .assignments
            .iter()
            .any(|assignment| assignment.artifact_id.as_str() == "c-sands")
    );
}

#[test]
fn crit_rate_cap_and_energy_recharge_floor_are_hard_constraints() {
    let scoring = engine();
    let mut inventory = Vec::new();
    for (index, slot) in SlotKey::ALL.iter().enumerate() {
        let mut artifact = crit_piece(
            &scoring,
            &format!("crit-{index}"),
            "GladiatorsFinale",
            *slot,
            4.0,
            None,
        );
        if *slot == SlotKey::Sands {
            artifact = piece(
                &scoring,
                "atk-sands",
                "GladiatorsFinale",
                SlotKey::Sands,
                StatKey::AtkPercent,
                &[("critRate_", 6.0), ("critDMG_", 4.0)],
            );
        }
        inventory.push(artifact);
    }
    inventory.push(piece(
        &scoring,
        "er-sands",
        "GladiatorsFinale",
        SlotKey::Sands,
        StatKey::EnergyRecharge,
        &[("critRate_", 2.0)],
    ));
    inventory.push(piece(
        &scoring,
        "er-flower",
        "GladiatorsFinale",
        SlotKey::Flower,
        StatKey::Hp,
        &[("enerRech_", 4.0), ("critRate_", 3.0)],
    ));
    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");

    let mut capped_request = request(
        vec![{
            let mut target = crit_target("cap");
            target.crit_rate_cap = Some(20.0);
            target
        }],
        policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
    );
    capped_request.objective = OptimizationObjective::NormalizedScore;
    let result = optimizer
        .solve(&inventory, &capped_request)
        .expect("capped solve");
    let build = solved_build(&result, "cap");
    assert_build_matches_engine(&inventory, &capped_request.demands[0], build);
    assert!(build.crit_rate_capped);
    assert!(build.crit_rate_total > 20.0);
    assert_close(build.crit_rate_counted, 20.0);
    assert!(build.crit_rate_excess > 0.0);

    let mut floor = crit_target("er-floor");
    floor.energy_recharge_min = Some(60.0);
    let result = optimizer
        .solve(
            &inventory,
            &request(
                vec![floor.clone()],
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
        )
        .expect("ER floor solve");
    let build = solved_build(&result, "er-floor");
    assert_build_matches_engine(&inventory, &floor, build);
    assert!(build.meets_energy_recharge_min);
    assert!(build.energy_recharge_total >= 60.0);
    assert!(
        build
            .assignments
            .iter()
            .any(|assignment| assignment.artifact_id.as_str() == "er-sands")
    );

    let mut impossible = floor;
    impossible.target_id = "er-unreachable".into();
    impossible.energy_recharge_min = Some(500.0);
    let result = optimizer
        .solve(
            &inventory,
            &request(
                vec![impossible],
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
        )
        .expect("infeasible solve");
    let outcome = &result.demands[0].outcome;
    match outcome {
        DemandOutcome::Infeasible {
            reason: InfeasibilityReason::EnergyRechargeFloorUnreachable { required, maximum },
        } => {
            assert_close(*required, 500.0);
            assert!(*maximum < *required);
            assert!(*maximum > 0.0);
        }
        other => panic!("expected energy-recharge infeasible reason, got {other:?}"),
    }

    let mut missing_slot = crit_target("missing-goblet");
    missing_slot
        .main_stat_weights
        .retain(|weight| weight.slot != SlotKey::Goblet);
    missing_slot.main_stat_weights.push(MainStatWeight {
        slot: SlotKey::Goblet,
        stat: StatKey::CryoDamageBonus,
        weight: 100,
    });
    let result = optimizer
        .solve(
            &inventory,
            &request(
                vec![missing_slot],
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
        )
        .expect("missing slot solve");
    match &result.demands[0].outcome {
        DemandOutcome::Infeasible {
            reason: InfeasibilityReason::MissingSlotCandidates { slots },
        } => assert_eq!(slots, &vec![SlotKey::Goblet]),
        other => panic!("expected missing slot reason, got {other:?}"),
    }

    let mut impossible_set = crit_target("impossible-set");
    impossible_set.set_constraint = SetConstraint::FourPiece {
        set_key: set_key("EmblemOfSeveredFate"),
    };
    let result = optimizer
        .solve(
            &inventory,
            &request(
                vec![impossible_set],
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
        )
        .expect("impossible set solve");
    assert!(matches!(
        &result.demands[0].outcome,
        DemandOutcome::Infeasible {
            reason: InfeasibilityReason::SetConstraintUnsatisfiable
        }
    ));
}

#[test]
fn equipment_and_allocation_policy_combinations_report_borrow_and_conflicts() {
    let scoring = engine();
    let inventory = tiered_inventory(&scoring);
    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");
    let demands = || {
        vec![
            demand("alpha", "HuTao", 10),
            demand("beta", "Xiangling", 20),
        ]
    };

    // Protected + Priority: foreign equipped is excluded; beta falls back to tier 2.
    let result = optimizer
        .solve(
            &inventory,
            &request(
                demands(),
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
        )
        .expect("protected priority");
    assert!(!result.conflicts.iter().any(|conflict| {
        conflict
            .shared_artifact_ids
            .iter()
            .any(|id| id.as_str().starts_with("owner-"))
    }));
    let alpha = solved_build(&result, "alpha");
    let beta = solved_build(&result, "beta");
    for assignment in &alpha.assignments {
        assert!(assignment.artifact_id.as_str().starts_with("tier1-"));
        assert!(assignment.borrowed_from.is_none());
    }
    for assignment in &beta.assignments {
        assert!(assignment.artifact_id.as_str().starts_with("tier2-"));
    }
    assert_eq!(result.conflicts.len(), 0);

    // Protected + Independent: both pick tier 1 and report five shared instances.
    let result = optimizer
        .solve(
            &inventory,
            &request(
                demands(),
                policy(EquipmentPolicy::Protected, AllocationPolicy::Independent),
            ),
        )
        .expect("protected independent");
    let alpha = solved_build(&result, "alpha");
    let beta = solved_build(&result, "beta");
    assert!(
        alpha
            .assignments
            .iter()
            .all(|assignment| assignment.artifact_id.as_str().starts_with("tier1-"))
    );
    assert!(
        beta.assignments
            .iter()
            .all(|assignment| assignment.artifact_id.as_str().starts_with("tier1-"))
    );
    assert_eq!(result.conflicts.len(), 1);
    assert_eq!(result.conflicts[0].shared_artifact_ids.len(), 5);
    assert_eq!(result.conflicts[0].first_target_id, "alpha");
    assert_eq!(result.conflicts[0].second_target_id, "beta");

    // Borrow + Priority: alpha borrows owner pieces, beta gets tier 1.
    let result = optimizer
        .solve(
            &inventory,
            &request(
                demands(),
                policy(EquipmentPolicy::Borrow, AllocationPolicy::Priority),
            ),
        )
        .expect("borrow priority");
    let alpha = solved_build(&result, "alpha");
    let beta = solved_build(&result, "beta");
    assert_eq!(alpha.borrowed_owners, vec![character("Owner")]);
    for assignment in &alpha.assignments {
        assert!(assignment.artifact_id.as_str().starts_with("owner-"));
        assert_eq!(assignment.borrowed_from, Some(character("Owner")));
    }
    for assignment in &beta.assignments {
        assert!(assignment.artifact_id.as_str().starts_with("tier1-"));
        assert!(assignment.borrowed_from.is_none());
    }
    assert_eq!(result.conflicts.len(), 0);

    // Borrow + Independent: both borrow all owner pieces and share five instances.
    let result = optimizer
        .solve(
            &inventory,
            &request(
                demands(),
                policy(EquipmentPolicy::Borrow, AllocationPolicy::Independent),
            ),
        )
        .expect("borrow independent");
    let alpha = solved_build(&result, "alpha");
    let beta = solved_build(&result, "beta");
    assert_eq!(alpha.borrowed_owners, vec![character("Owner")]);
    assert_eq!(beta.borrowed_owners, vec![character("Owner")]);
    assert_eq!(result.conflicts.len(), 1);
    assert_eq!(result.conflicts[0].shared_artifact_ids.len(), 5);

    assert_build_matches_engine(&inventory, &crit_target("alpha"), alpha);
    assert_build_matches_engine(&inventory, &crit_target("beta"), beta);
}

#[test]
fn reserved_ids_are_excluded_across_policies() {
    let scoring = engine();
    let inventory = tiered_inventory(&scoring);
    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");
    let reserved: BTreeSet<ArtifactId> = ["owner-0", "tier1-1"]
        .into_iter()
        .map(|id| ArtifactId::new(id).expect("id"))
        .collect();
    for equipment in [EquipmentPolicy::Protected, EquipmentPolicy::Borrow] {
        for allocation in [AllocationPolicy::Priority, AllocationPolicy::Independent] {
            let mut req = request(
                vec![demand("alpha", "HuTao", 10)],
                policy(equipment, allocation),
            );
            req.reserved_ids = reserved.clone();
            let result = optimizer.solve(&inventory, &req).expect("reserved solve");
            let build = solved_build(&result, "alpha");
            for assignment in &build.assignments {
                assert!(!reserved.contains(&assignment.artifact_id));
            }
        }
    }
}

#[test]
fn non_transitive_scenarios_keep_a_and_c_shareable() {
    let scoring = engine();
    let mut inventory = Vec::new();
    for (index, slot) in SlotKey::ALL.iter().enumerate() {
        inventory.push(crit_piece(
            &scoring,
            &format!("top-{index}"),
            "GladiatorsFinale",
            *slot,
            5.0,
            None,
        ));
        inventory.push(crit_piece(
            &scoring,
            &format!("alt-{index}"),
            "GladiatorsFinale",
            *slot,
            2.0,
            None,
        ));
    }
    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");
    let scenarios = vec![
        OptimizationScenario {
            scenario_id: "scene-ab".into(),
            demand_ids: vec!["a".into(), "b".into()],
        },
        OptimizationScenario {
            scenario_id: "scene-bc".into(),
            demand_ids: vec!["b".into(), "c".into()],
        },
    ];
    let demands = || {
        vec![
            demand("a", "HuTao", 10),
            demand("b", "Xiangling", 20),
            demand("c", "Yelan", 30),
        ]
    };

    let mut priority_request = request(
        demands(),
        policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
    );
    priority_request.scenarios = scenarios.clone();
    let result = optimizer
        .solve(&inventory, &priority_request)
        .expect("priority scenarios");
    let a = solved_build(&result, "a");
    let b = solved_build(&result, "b");
    let c = solved_build(&result, "c");
    let ids = |build: &OptimizedBuild| -> BTreeSet<ArtifactId> {
        build
            .assignments
            .iter()
            .map(|assignment| assignment.artifact_id.clone())
            .collect()
    };
    let a_ids = ids(a);
    let b_ids = ids(b);
    let c_ids = ids(c);
    assert!(a_ids.is_disjoint(&b_ids));
    assert!(b_ids.is_disjoint(&c_ids));
    assert_eq!(
        a_ids, c_ids,
        "A and C are not exclusive and share top pieces"
    );
    assert_eq!(result.conflicts.len(), 0);

    let mut independent_request = request(
        demands(),
        policy(EquipmentPolicy::Protected, AllocationPolicy::Independent),
    );
    independent_request.scenarios = scenarios;
    let result = optimizer
        .solve(&inventory, &independent_request)
        .expect("independent scenarios");
    let conflict_pairs: BTreeSet<(String, String)> = result
        .conflicts
        .iter()
        .map(|conflict| {
            (
                conflict.first_target_id.clone(),
                conflict.second_target_id.clone(),
            )
        })
        .collect();
    assert_eq!(
        conflict_pairs,
        BTreeSet::from([
            ("a".to_string(), "b".to_string()),
            ("b".to_string(), "c".to_string()),
        ])
    );
    assert!(!conflict_pairs.contains(&("a".to_string(), "c".to_string())));
}

#[test]
fn default_conflict_rule_allows_same_character_swap_but_blocks_different_characters() {
    let scoring = engine();
    let mut inventory = Vec::new();
    for (index, slot) in SlotKey::ALL.iter().enumerate() {
        inventory.push(crit_piece(
            &scoring,
            &format!("top-{index}"),
            "GladiatorsFinale",
            *slot,
            5.0,
            None,
        ));
    }
    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");
    let same_character_demands = vec![
        demand("hu-main", "HuTao", 10),
        demand("hu-sub", "HuTao", 20),
    ];
    let result = optimizer
        .solve(
            &inventory,
            &request(
                same_character_demands,
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
        )
        .expect("same-character swap");
    assert_eq!(
        solved_build(&result, "hu-main").assignments,
        solved_build(&result, "hu-sub").assignments
    );

    let different_character_demands = vec![
        demand("hu-main", "HuTao", 10),
        demand("xl-main", "Xiangling", 20),
    ];
    let result = optimizer
        .solve(
            &inventory,
            &request(
                different_character_demands,
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
        )
        .expect("different character conflict");
    assert!(matches!(
        result.demands[1].outcome,
        DemandOutcome::Infeasible {
            reason: InfeasibilityReason::MissingSlotCandidates { .. }
        }
    ));
}

#[test]
fn baseline_delta_reflects_current_equipment_and_own_equipment_is_not_borrowed() {
    let scoring = engine();
    let mut inventory = Vec::new();
    for (index, slot) in SlotKey::ALL.iter().enumerate() {
        inventory.push(crit_piece(
            &scoring,
            &format!("own-{index}"),
            "GladiatorsFinale",
            *slot,
            1.0,
            Some("HuTao"),
        ));
        inventory.push(crit_piece(
            &scoring,
            &format!("idle-{index}"),
            "GladiatorsFinale",
            *slot,
            5.0,
            None,
        ));
    }
    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");
    let mut target = crit_target("hu");
    target.character_key = character("HuTao");
    target.crit_rate_cap = None;
    let mut req = request(
        vec![target.clone()],
        policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
    );
    req.objective = OptimizationObjective::WeightedRolls;
    let result = optimizer.solve(&inventory, &req).expect("baseline solve");
    let build = solved_build(&result, "hu");
    assert_build_matches_engine(&inventory, &target, build);
    assert_close(build.baseline_weighted_rolls, 5.0);
    assert_close(build.weighted_rolls, 25.0);
    assert_close(build.delta_weighted_rolls, 20.0);
    assert!(build.baseline_normalized_score > 0.0);
    assert!(build.normalized_score > build.baseline_normalized_score);
    for assignment in &build.assignments {
        assert!(assignment.borrowed_from.is_none());
        assert!(assignment.artifact_id.as_str().starts_with("idle-"));
    }
    assert_eq!(build.borrowed_owners.len(), 0);
}

#[test]
fn invalid_requests_and_config_errors_are_reported() {
    let scoring = engine();
    let inventory = tiered_inventory(&scoring);
    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");

    let duplicate_demands = request(
        vec![demand("same", "HuTao", 10), demand("same", "Xiangling", 20)],
        policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
    );
    assert!(matches!(
        optimizer.solve(&inventory, &duplicate_demands),
        Err(EngineError::InvalidOptimization(_))
    ));

    let mut unknown_scenario = request(
        vec![demand("alpha", "HuTao", 10)],
        policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
    );
    unknown_scenario.scenarios.push(OptimizationScenario {
        scenario_id: "scene".into(),
        demand_ids: vec!["missing".into()],
    });
    assert!(matches!(
        optimizer.solve(&inventory, &unknown_scenario),
        Err(EngineError::InvalidOptimization(_))
    ));

    let mut duplicate_scenario = unknown_scenario.clone();
    duplicate_scenario.scenarios = vec![
        OptimizationScenario {
            scenario_id: "scene".into(),
            demand_ids: vec!["alpha".into()],
        },
        OptimizationScenario {
            scenario_id: "scene".into(),
            demand_ids: vec!["alpha".into()],
        },
    ];
    assert!(matches!(
        optimizer.solve(&inventory, &duplicate_scenario),
        Err(EngineError::InvalidOptimization(_))
    ));

    let mut repeated_member = request(
        vec![demand("alpha", "HuTao", 10)],
        policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
    );
    repeated_member.scenarios.push(OptimizationScenario {
        scenario_id: "scene".into(),
        demand_ids: vec!["alpha".into(), "alpha".into()],
    });
    assert!(matches!(
        optimizer.solve(&inventory, &repeated_member),
        Err(EngineError::InvalidOptimization(_))
    ));

    let invalid_target = request(
        vec![demand("", "HuTao", 10)],
        policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
    );
    assert!(matches!(
        optimizer.solve(&inventory, &invalid_target),
        Err(EngineError::InvalidBuildTarget(_))
    ));

    let valid_request = request(
        vec![demand("alpha", "HuTao", 10)],
        policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
    );
    for config in [
        OptimizerConfig {
            max_candidates_per_slot: 0,
            ..OptimizerConfig::default()
        },
        OptimizerConfig {
            progress_interval_nodes: 0,
            ..OptimizerConfig::default()
        },
    ] {
        let configured = ArtifactOptimizer::new(scoring.clone(), config);
        assert!(matches!(
            configured.solve(&inventory, &valid_request),
            Err(EngineError::InvalidOptimization(_))
        ));
    }
}

#[test]
fn cancellation_tokens_interrupt_before_and_during_search() {
    let scoring = engine();
    let inventory = tiered_inventory(&scoring);
    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");

    let cancelled = AtomicBool::new(true);
    let control = SolveControl::new().with_cancel(&cancelled);
    let result = optimizer
        .solve_with_control(
            &inventory,
            &request(
                vec![demand("alpha", "HuTao", 10)],
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
            &control,
        )
        .expect("pre-cancelled solve");
    assert!(result.cancelled);
    assert!(matches!(
        result.demands[0].outcome,
        DemandOutcome::Cancelled
    ));
    assert_eq!(result.nodes_explored, 0);

    let flag = Arc::new(AtomicBool::new(false));
    let calls = Arc::new(AtomicUsize::new(0));
    let phases = RefCell::new(Vec::new());
    let flag_for_cb = Arc::clone(&flag);
    let calls_for_cb = Arc::clone(&calls);
    let callback = |progress: OptimizationProgress| {
        calls_for_cb.fetch_add(1, Ordering::Relaxed);
        phases.borrow_mut().push(progress.phase);
        if progress.phase == ProgressPhase::Searching {
            flag_for_cb.store(true, Ordering::Relaxed);
        }
    };
    let config = OptimizerConfig {
        progress_interval_nodes: 1,
        ..OptimizerConfig::default()
    };
    let mut custom = ArtifactOptimizer::baseline().expect("baseline");
    custom.config = config;
    let control = SolveControl::new()
        .with_cancel(&flag)
        .with_progress(&callback);
    let result = custom
        .solve_with_control(
            &inventory,
            &request(
                vec![demand("alpha", "HuTao", 10)],
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
            &control,
        )
        .expect("mid-run cancelled solve");
    assert!(result.cancelled);
    assert!(calls.load(Ordering::Relaxed) > 0);
    assert!(result.nodes_explored > 0);
    assert!(matches!(
        result.demands[0].outcome,
        DemandOutcome::Cancelled
    ));
    assert!(phases.borrow().contains(&ProgressPhase::Searching));

    let _ = optimizer;
}

#[test]
fn progress_callback_reports_full_lifecycle_and_state() {
    let scoring = engine();
    let inventory = tiered_inventory(&scoring);
    let config = OptimizerConfig {
        progress_interval_nodes: 1,
        ..OptimizerConfig::default()
    };
    let optimizer = ArtifactOptimizer::new(scoring, config);
    let phases = RefCell::new(Vec::new());
    let callback = |progress: OptimizationProgress| {
        phases.borrow_mut().push(progress.phase);
    };
    let control = SolveControl::new().with_progress(&callback);
    let result = optimizer
        .solve_with_control(
            &inventory,
            &request(
                vec![demand("alpha", "HuTao", 10)],
                policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
            ),
            &control,
        )
        .expect("progress solve");
    assert!(!result.cancelled);
    let recorded = phases.borrow();
    assert!(recorded.contains(&ProgressPhase::DemandStarted));
    assert!(recorded.contains(&ProgressPhase::Searching));
    assert!(recorded.contains(&ProgressPhase::DemandFinished));
    assert!(recorded.contains(&ProgressPhase::Finished));
}

fn synthetic_inventory(scoring: &ScoringEngine, count: usize) -> Vec<Artifact> {
    let sets = [
        "GladiatorsFinale",
        "EmblemOfSeveredFate",
        "CrimsonWitchOfFlames",
        "ViridescentVenerer",
        "HuskOfOpulentDreams",
        "DeepwoodMemories",
        "GildedDreams",
        "NoblesseOblige",
        "BlizzardStrayer",
        "Thundersoother",
    ];
    let sands_mains = [
        StatKey::AtkPercent,
        StatKey::EnergyRecharge,
        StatKey::HpPercent,
        StatKey::DefPercent,
    ];
    let goblet_mains = [
        StatKey::PyroDamageBonus,
        StatKey::HydroDamageBonus,
        StatKey::CryoDamageBonus,
        StatKey::ElectroDamageBonus,
        StatKey::AnemoDamageBonus,
        StatKey::GeoDamageBonus,
        StatKey::DendroDamageBonus,
        StatKey::PhysicalDamageBonus,
    ];
    let circlet_mains = [
        StatKey::CritRate,
        StatKey::CritDamage,
        StatKey::AtkPercent,
        StatKey::HpPercent,
        StatKey::DefPercent,
    ];
    let substat_keys = ["critRate_", "critDMG_", "atk_", "enerRech_"];
    let per_slot = count / 5;
    let mut inventory = Vec::with_capacity(count);
    for (slot_index, slot) in SlotKey::ALL.iter().enumerate() {
        for index in 0..per_slot {
            let seed = index * 17 + slot_index * 31;
            let group = index / sets.len();
            let main = match slot {
                SlotKey::Flower => StatKey::Hp,
                SlotKey::Plume => StatKey::Atk,
                SlotKey::Sands => sands_mains[group % sands_mains.len()],
                SlotKey::Goblet => goblet_mains[group % goblet_mains.len()],
                SlotKey::Circlet => circlet_mains[group % circlet_mains.len()],
            };
            let substats = substat_keys
                .iter()
                .enumerate()
                .map(|(sub_index, key)| {
                    let rolls =
                        f64::from(u32::try_from(1 + (seed + sub_index * 13) % 4).unwrap_or(1));
                    substat(key, tier(scoring, key) * rolls, &[])
                })
                .collect();
            let mut artifact = artifact(
                &format!("synthetic-{slot_index}-{index}"),
                sets[(index + slot_index * 3) % sets.len()],
                *slot,
                5,
                20,
                main,
                substats,
            );
            if index % 97 == 0 {
                artifact.location = Some(character("Owner"));
            }
            inventory.push(artifact);
        }
    }
    inventory
}

fn performance_demands(count: usize) -> Vec<BuildTarget> {
    let constraints = [
        SetConstraint::FourPiece {
            set_key: set_key("GladiatorsFinale"),
        },
        SetConstraint::TwoPlusTwo {
            first: set_key("EmblemOfSeveredFate"),
            second: set_key("CrimsonWitchOfFlames"),
        },
        SetConstraint::Any,
        SetConstraint::FourPiece {
            set_key: set_key("ViridescentVenerer"),
        },
        SetConstraint::TwoPlusTwo {
            first: set_key("HuskOfOpulentDreams"),
            second: set_key("DeepwoodMemories"),
        },
        SetConstraint::Any,
        SetConstraint::FourPiece {
            set_key: set_key("GildedDreams"),
        },
        SetConstraint::TwoPlusTwo {
            first: set_key("BlizzardStrayer"),
            second: set_key("Thundersoother"),
        },
    ];
    (0..count)
        .map(|index| {
            let mut target = crit_target(&format!("perf-{index}"));
            target.character_key = character(&format!("PerfChar{}", index + 1));
            target.priority = u32::try_from(10 * (index + 1)).unwrap_or(10);
            target.set_constraint = constraints[index % constraints.len()].clone();
            target.crit_rate_cap = if index % 2 == 0 { Some(80.0) } else { None };
            target.energy_recharge_min = if index % 3 == 0 { Some(120.0) } else { None };
            target
        })
        .collect()
}

#[test]
fn synthetic_2500_inventory_solves_four_to_eight_demands_subsecond() {
    let scoring = engine();
    let inventory = synthetic_inventory(&scoring, 2500);
    assert_eq!(inventory.len(), 2500);
    let optimizer = ArtifactOptimizer::baseline().expect("optimizer");
    for count in [4_usize, 8] {
        let demands = performance_demands(count);
        let mut req = request(
            demands.clone(),
            policy(EquipmentPolicy::Protected, AllocationPolicy::Priority),
        );
        req.objective = if count == 4 {
            OptimizationObjective::WeightedRolls
        } else {
            OptimizationObjective::NormalizedScore
        };
        let started = Instant::now();
        let result = optimizer.solve(&inventory, &req).expect("synthetic solve");
        let elapsed = started.elapsed();
        eprintln!(
            "artifact optimizer benchmark: 2500 artifacts, {count} demands, objective={:?}, elapsed={}ms, nodes={}, combinations={}",
            req.objective,
            elapsed.as_millis(),
            result.nodes_explored,
            result.combinations_evaluated
        );
        assert!(!result.cancelled);
        assert_eq!(result.demands.len(), count);
        for solution in &result.demands {
            let DemandOutcome::Solved { build } = &solution.outcome else {
                panic!(
                    "expected solved synthetic demand {}, got {:?}",
                    solution.target_id, solution.outcome
                );
            };
            assert!(build.meets_energy_recharge_min);
            let target = demands
                .iter()
                .find(|target| target.target_id == solution.target_id)
                .expect("target");
            assert_build_matches_engine(&inventory, target, build);
        }
        assert!(
            elapsed < Duration::from_secs(1),
            "synthetic {count}-demand solve took {elapsed:?}"
        );
    }
}
