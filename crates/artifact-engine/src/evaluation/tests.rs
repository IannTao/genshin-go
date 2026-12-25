#![expect(
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "test fixtures and multi-assertion scenarios fail fast with their context"
)]

use std::sync::atomic::AtomicBool;

use genshin_data::{
    entities::Rarity,
    keys::{CharacterKey, SlotKey, StatKey},
};

use super::*;
use crate::{
    builds::BuildTarget,
    config::{AllocationPolicy, EquipmentPolicy, ScenarioPolicy},
    scoring::ScoringEngine,
    test_support::{artifact, crit_target, stat_key, substat},
};

fn engine() -> ScoringEngine {
    ScoringEngine::baseline().expect("scoring engine")
}

fn character(name: &str) -> CharacterKey {
    CharacterKey::from_key(name).expect("character key")
}

fn tier(engine: &ScoringEngine, stat: &str) -> f64 {
    engine
        .substat_reference(Rarity::Five, stat_key(stat))
        .expect("tier")
        .max
}

fn piece(
    engine: &ScoringEngine,
    id: &str,
    slot: SlotKey,
    main: StatKey,
    crit_rolls: f64,
) -> crate::model::Artifact {
    let substats = if crit_rolls > 0.0 {
        vec![substat(
            "critRate_",
            tier(engine, "critRate_") * crit_rolls,
            &[],
        )]
    } else {
        Vec::new()
    };
    artifact(id, "GladiatorsFinale", slot, 5, 20, main, substats)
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

fn target(id: &str, character_name: &str, priority: u32) -> BuildTarget {
    let mut target = crit_target(id);
    target.character_key = character(character_name);
    target.priority = priority;
    target.crit_rate_cap = None;
    target
}

fn assert_close(left: f64, right: f64) {
    assert!(
        (left - right).abs() <= 1e-6,
        "expected {left} to be close to {right}"
    );
}

#[test]
fn waterfall_allocates_by_priority_and_marks_short_slot() {
    let scoring = engine();
    let mut inventory = Vec::new();
    for (index, slot) in SlotKey::ALL.iter().enumerate() {
        inventory.push(piece(
            &scoring,
            &format!("top-{index}"),
            *slot,
            slot_main(*slot),
            6.0,
        ));
        let rolls = if *slot == SlotKey::Goblet { 0.0 } else { 5.0 };
        inventory.push(piece(
            &scoring,
            &format!("alt-{index}"),
            *slot,
            slot_main(*slot),
            rolls,
        ));
    }
    let evaluator = EvaluationEngine::baseline().expect("evaluator");
    let config = EvaluationConfig::default();
    // Input order is reversed so priority ordering is observable in output.
    let targets = vec![
        target("beta", "Xiangling", 20),
        target("alpha", "HuTao", 10),
    ];
    let evaluation = evaluator
        .evaluate_baseline(&inventory, &targets, &config)
        .expect("waterfall evaluation");
    assert!(!evaluation.cancelled);
    assert_eq!(evaluation.conflicts.len(), 0);
    assert_eq!(evaluation.characters.len(), 2);
    assert_eq!(evaluation.characters[0].target_id, "alpha");
    assert_eq!(evaluation.characters[1].target_id, "beta");

    let alpha = &evaluation.characters[0];
    let beta = &evaluation.characters[1];
    assert_eq!(alpha.status, CompletionStatus::Solved);
    assert_eq!(beta.status, CompletionStatus::Solved);
    assert!(alpha.overall_completion > beta.overall_completion);
    assert_eq!(alpha.weak_slots.len(), 0);
    assert!(alpha.weakest_slot.is_some());
    for slot in &alpha.slots {
        assert!(
            slot.artifact_id
                .as_ref()
                .is_some_and(|id| id.as_str().starts_with("top-"))
        );
    }
    for slot in &beta.slots {
        assert!(
            slot.artifact_id
                .as_ref()
                .is_some_and(|id| id.as_str().starts_with("alt-")),
            "priority allocation must block alpha's top pieces for beta"
        );
    }

    assert_eq!(beta.weakest_slot, Some(SlotKey::Goblet));
    assert_eq!(beta.weak_slots, vec![SlotKey::Goblet]);
    let goblet = beta
        .slots
        .iter()
        .find(|slot| slot.slot == SlotKey::Goblet)
        .expect("goblet");
    assert!(goblet.weak);
    assert_close(goblet.normalized_score, 30.0);
    assert_close(goblet.gap_to_target, 70.0);
    assert_close(goblet.target_score, 100.0);
    for character in [alpha, beta] {
        assert_eq!(character.slots.len(), 5);
        let mean: f64 = character
            .slots
            .iter()
            .map(|slot| slot.normalized_score)
            .sum::<f64>()
            / 5.0;
        assert_close(character.overall_completion, mean);
        assert_close(character.overall_gap_to_target, 100.0 - mean);
        for slot in &character.slots {
            assert_close(slot.gap_to_target, (100.0 - slot.normalized_score).max(0.0));
            assert_eq!(slot.weak, slot.normalized_score + 1e-9 < 60.0);
        }
    }
    assert_close(
        evaluation.baseline_score,
        alpha.overall_completion + beta.overall_completion,
    );
    assert_close(
        evaluation.total_weighted_rolls,
        alpha.overall_weighted_rolls + beta.overall_weighted_rolls,
    );

    let configurable = EvaluationConfig {
        weak_slot_threshold: 70.0,
        target_slot_score: 80.0,
        ..EvaluationConfig::default()
    };
    let evaluation = evaluator
        .evaluate_baseline(&inventory, &targets, &configurable)
        .expect("threshold evaluation");
    let beta = &evaluation.characters[1];
    assert!(beta.weak_slots.contains(&SlotKey::Goblet));
    let alpha = &evaluation.characters[0];
    assert_close(alpha.slots[0].target_score, 80.0);
    assert_close(
        alpha.slots[0].gap_to_target,
        (80.0 - alpha.slots[0].normalized_score).max(0.0),
    );
}

#[test]
fn evaluation_reports_infeasible_cancelled_and_policy_forwarding() {
    let scoring = engine();
    let mut inventory = Vec::new();
    for (index, slot) in SlotKey::ALL.iter().enumerate() {
        inventory.push(piece(
            &scoring,
            &format!("own-{index}"),
            *slot,
            slot_main(*slot),
            6.0,
        ));
    }
    let evaluator = EvaluationEngine::baseline().expect("evaluator");

    let mut missing = target("missing", "HuTao", 10);
    missing
        .main_stat_weights
        .retain(|weight| weight.slot != SlotKey::Goblet);
    missing
        .main_stat_weights
        .push(crate::builds::MainStatWeight {
            slot: SlotKey::Goblet,
            stat: StatKey::CryoDamageBonus,
            weight: 100,
        });
    let evaluation = evaluator
        .evaluate_baseline(&inventory, &[missing], &EvaluationConfig::default())
        .expect("infeasible evaluation");
    let completion = &evaluation.characters[0];
    assert!(matches!(
        completion.status,
        CompletionStatus::Infeasible {
            reason: crate::optimizer::InfeasibilityReason::MissingSlotCandidates { .. }
        }
    ));
    assert_close(completion.overall_completion, 0.0);
    assert_close(completion.overall_gap_to_target, 100.0);
    assert_eq!(completion.weakest_slot, None);
    assert_eq!(completion.weak_slots.len(), 0);
    assert_eq!(completion.slots.len(), 5);
    assert!(completion.slots.iter().all(|slot| !slot.weak));
    assert_close(evaluation.baseline_score, 0.0);

    let cancelled = AtomicBool::new(true);
    let control = SolveControl::new().with_cancel(&cancelled);
    let evaluation = evaluator
        .evaluate(
            &inventory,
            &[target("alpha", "HuTao", 10)],
            &EvaluationConfig::default(),
            &control,
        )
        .expect("cancelled evaluation");
    assert!(evaluation.cancelled);
    assert_eq!(evaluation.characters[0].status, CompletionStatus::Cancelled);
    assert_close(evaluation.baseline_score, 0.0);

    let bad_config = EvaluationConfig {
        weak_slot_threshold: 120.0,
        ..EvaluationConfig::default()
    };
    assert!(matches!(
        evaluator.evaluate_baseline(&inventory, &[], &bad_config),
        Err(EngineError::InvalidConfig(_))
    ));

    // Equipment and allocation policies are forwarded to the optimizer.
    let mut equipped = inventory.clone();
    for (index, slot) in SlotKey::ALL.iter().enumerate() {
        equipped.push({
            let mut item = piece(
                &scoring,
                &format!("borrowed-{index}"),
                *slot,
                slot_main(*slot),
                8.0,
            );
            item.location = Some(character("Owner"));
            item
        });
    }
    let borrow_config = EvaluationConfig {
        policy: ScenarioPolicy {
            equipment: EquipmentPolicy::Borrow,
            allocation: AllocationPolicy::Independent,
        },
        ..EvaluationConfig::default()
    };
    let targets = vec![
        target("alpha", "HuTao", 10),
        target("beta", "Xiangling", 20),
    ];
    let evaluation = evaluator
        .evaluate_baseline(&equipped, &targets, &borrow_config)
        .expect("borrow evaluation");
    assert_eq!(evaluation.conflicts.len(), 1);
    let alpha = &evaluation.characters[0];
    assert_eq!(alpha.borrowed_owners, vec![character("Owner")]);
    assert!(
        alpha
            .slots
            .iter()
            .all(|slot| slot.borrowed_from == Some(character("Owner")))
    );
}
