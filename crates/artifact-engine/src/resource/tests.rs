use std::{cell::Cell, collections::BTreeMap, sync::atomic::AtomicBool};

use genshin_data::{
    entities::Rarity,
    keys::{ArtifactSetKey, SlotKey, StatKey},
};

use super::*;
use crate::{
    builds::SetConstraint,
    evaluation::{EvaluationConfig, EvaluationEngine},
    test_support::{artifact, crit_target, set_key, stat_key, substat, target_with_weights},
};

const FIVE_STAR_SET: &str = "EmblemOfSeveredFate";

fn piece(
    id: &str,
    set: &str,
    slot: SlotKey,
    main: StatKey,
    substats: Vec<crate::ArtifactSubstat>,
) -> Artifact {
    artifact(id, set, slot, 5, 20, main, substats)
}

fn simple_piece(id: &str, slot: SlotKey, main: StatKey) -> Artifact {
    piece(
        id,
        FIVE_STAR_SET,
        slot,
        main,
        vec![
            substat("critRate_", 6.2, &[3.1, 3.1]),
            substat("critDMG_", 12.4, &[6.2, 6.2]),
            substat("atk_", 4.7, &[4.7]),
        ],
    )
}

fn base_inventory() -> Vec<Artifact> {
    vec![
        simple_piece("flower", SlotKey::Flower, StatKey::Hp),
        simple_piece("plume", SlotKey::Plume, StatKey::Atk),
        simple_piece("sands", SlotKey::Sands, StatKey::AtkPercent),
        simple_piece("goblet", SlotKey::Goblet, StatKey::PyroDamageBonus),
        piece(
            "circlet",
            FIVE_STAR_SET,
            SlotKey::Circlet,
            StatKey::CritRate,
            vec![
                substat("critDMG_", 21.0, &[7.0, 7.0, 7.0]),
                substat("critRate_", 9.3, &[3.1, 3.1, 3.1]),
                substat("atk_", 9.4, &[4.7, 4.7]),
                substat("hp_", 4.7, &[4.7]),
            ],
        ),
    ]
}

#[test]
fn slot_costs_match_the_resource_models() {
    assert_eq!(elixir_cost(SlotKey::Flower), 1);
    assert_eq!(elixir_cost(SlotKey::Plume), 1);
    assert_eq!(elixir_cost(SlotKey::Sands), 2);
    assert_eq!(elixir_cost(SlotKey::Goblet), 4);
    assert_eq!(elixir_cost(SlotKey::Circlet), 3);
    assert_eq!(dust_cost(SlotKey::Flower), 1);
    assert_eq!(dust_cost(SlotKey::Plume), 1);
    assert_eq!(dust_cost(SlotKey::Sands), 2);
    assert_eq!(dust_cost(SlotKey::Goblet), 2);
    assert_eq!(dust_cost(SlotKey::Circlet), 2);
}

#[test]
fn enlightenment_cycle_crosses_threshold_immediately_and_cycles_guarantees() {
    let mut progress = 0_u8;
    let mut stage = 0_u8;
    let mut guarantees = Vec::new();
    for _ in 0..5 {
        let step = advance_enlightenment(progress, stage, 1).expect("valid dust step");
        if step.crossed {
            guarantees.push(step.guarantee);
        }
        progress = step.progress_after;
        stage = step.stage_after;
    }
    assert_eq!(guarantees.len(), 0);
    assert_eq!((progress, stage), (5, 0));
    let first_cross = advance_enlightenment(progress, stage, 1).expect("cross first node");
    assert!(first_cross.crossed);
    assert_eq!(
        (first_cross.progress_after, first_cross.stage_after),
        (0, 1)
    );

    let second_cross = advance_enlightenment(5, 1, 1).expect("cross second node");
    assert!(second_cross.crossed);
    assert_eq!(second_cross.guarantee, 3);
    assert_eq!(second_cross.stage_after, 2);

    let third_cross = advance_enlightenment(5, 2, 1).expect("cross third node");
    assert!(third_cross.crossed);
    assert_eq!(third_cross.guarantee, 4);
    assert_eq!(third_cross.stage_after, 0);

    let no_cross = advance_enlightenment(2, 1, 1).expect("ordinary reshape");
    assert!(!no_cross.crossed);
    assert_eq!(no_cross.guarantee, BASE_DUST_GUARANTEE);
    assert_eq!(no_cross.progress_after, 3);
    assert_eq!(no_cross.stage_after, 1);

    let exact_two_dust = advance_enlightenment(4, 0, 2).expect("two-dust threshold");
    assert!(exact_two_dust.crossed);
    assert_eq!(exact_two_dust.guarantee, 3);
    assert_eq!(exact_two_dust.progress_after, 0);
    assert_eq!(exact_two_dust.stage_after, 1);

    let overflow_two_dust = advance_enlightenment(5, 1, 2).expect("overflowing threshold");
    assert!(overflow_two_dust.crossed);
    assert_eq!(overflow_two_dust.guarantee, 3);
    assert_eq!(overflow_two_dust.progress_after, 1);
    assert_eq!(overflow_two_dust.stage_after, 2);

    assert!(advance_enlightenment(6, 0, 1).is_err());
    assert!(advance_enlightenment(0, 3, 1).is_err());
    assert!(advance_enlightenment(0, 0, 0).is_err());
    assert_eq!(next_enlightenment_guarantee(2), 4);
}

#[test]
fn elixir_distribution_enforces_two_locked_hits_and_sums_to_one() {
    let target = crit_target("hutao");
    let scoring = ScoringEngine::baseline().expect("scoring");
    let keys = [
        stat_key("critRate_"),
        stat_key("critDMG_"),
        stat_key("atk_"),
        stat_key("hp_"),
    ];
    let locked = [stat_key("critRate_"), stat_key("critDMG_")];
    let mut cache = DistributionCache::default();
    let guaranteed = upgrade_distribution(&scoring, &mut cache, &target, keys, locked, 5, 2)
        .expect("guaranteed distribution");
    let guaranteed_total: f64 = guaranteed.values().sum();
    assert!((guaranteed_total - 1.0).abs() < 1e-9);
    let minimum_guaranteed = *guaranteed.keys().min().expect("minimum outcome");

    let mut no_guarantee_cache = DistributionCache::default();
    let unconstrained = upgrade_distribution(
        &scoring,
        &mut no_guarantee_cache,
        &target,
        keys,
        locked,
        5,
        0,
    )
    .expect("unconstrained distribution");
    let minimum_unconstrained = *unconstrained.keys().min().expect("minimum outcome");
    assert!(minimum_guaranteed > minimum_unconstrained);
    let maximum_guaranteed = *guaranteed.keys().max().expect("maximum outcome");
    let maximum_unconstrained = *unconstrained.keys().max().expect("maximum outcome");
    assert_eq!(maximum_guaranteed, maximum_unconstrained);

    // Every reachable outcome at the guarantee floor must have at least two
    // locked-pair hits when all upgrade weight is concentrated on the pair.
    let pair_only_target = target_with_weights(
        "pair-only",
        &[("critRate_", 100), ("critDMG_", 100)],
        None,
        None,
    );
    let mut pair_cache = DistributionCache::default();
    let pair_distribution = upgrade_distribution(
        &scoring,
        &mut pair_cache,
        &pair_only_target,
        keys,
        locked,
        5,
        2,
    )
    .expect("pair-only distribution");
    let crit_reference = scoring
        .substat_reference(Rarity::Five, StatKey::CritRate)
        .expect("crit tiers");
    let minimum_hit_units =
        (2.0 * crit_reference.min / crit_reference.max * WEIGHT_SCALE).floor() as i64;
    let minimum_pair_units = *pair_distribution
        .keys()
        .min()
        .expect("minimum pair outcome");
    assert!(
        minimum_pair_units >= minimum_hit_units,
        "minimum {minimum_pair_units} should reflect two locked hits (at least {minimum_hit_units})"
    );

    // The four-enhancement variant shares the same two-hit floor.
    let mut four_cache = DistributionCache::default();
    let four_rolls = upgrade_distribution(
        &scoring,
        &mut four_cache,
        &pair_only_target,
        keys,
        locked,
        4,
        2,
    )
    .expect("four-roll distribution");
    let total: f64 = four_rolls.values().sum();
    assert!((total - 1.0).abs() < 1e-9);
    let minimum_four = *four_rolls.keys().min().expect("minimum four-roll outcome");
    assert!(minimum_four >= minimum_hit_units);
}

#[test]
fn elixir_plan_reports_costs_probabilities_and_unit_gain() {
    let engine = ResourceEngine::baseline().expect("resource engine");
    let inventory = base_inventory();
    let target = crit_target("hutao");
    let plan = engine
        .plan_elixir(&inventory, &target)
        .expect("elixir plan");
    assert_ne!(plan.recommendations.len(), 0);
    for recommendation in &plan.recommendations {
        assert_eq!(recommendation.cost, elixir_cost(recommendation.slot));
        assert!(recommendation.expected_gain > 0.0);
        assert!((0.0..=1.0).contains(&recommendation.improvement_probability));
        assert!(
            (recommendation.gain_per_cost
                - recommendation.expected_gain / f64::from(recommendation.cost))
            .abs()
                < 1e-9
        );
    }
    let slots: std::collections::BTreeSet<_> =
        plan.recommendations.iter().map(|item| item.slot).collect();
    assert!(slots.contains(&SlotKey::Flower));
    assert!(slots.contains(&SlotKey::Goblet));

    let evaluation = EvaluationEngine::baseline().expect("evaluation engine");
    let baseline = evaluation
        .baseline_score(
            &inventory,
            std::slice::from_ref(&target),
            &EvaluationConfig::default(),
        )
        .expect("baseline score");
    assert!(
        (baseline - plan.baseline_score).abs() < 1e-6,
        "planning baseline {0} should equal evaluation baseline {baseline}",
        plan.baseline_score
    );
}

#[test]
fn elixir_plan_prefers_four_piece_and_allows_off_piece_reselection() {
    let engine = ResourceEngine::baseline().expect("resource engine");
    let mut inventory = base_inventory();
    let target_set = ArtifactSetKey::from_key(FIVE_STAR_SET).expect("set");
    let mut target = crit_target("hutao");
    target.set_constraint = SetConstraint::FourPiece {
        set_key: target_set.clone(),
    };
    // Swap the goblet to another set so it must be the off-piece today.
    inventory[3] = simple_piece("goblet-off", SlotKey::Goblet, StatKey::PyroDamageBonus);
    inventory[3].set_key = set_key("GladiatorsFinale");
    let plan = engine
        .plan_elixir(&inventory, &target)
        .expect("four-piece plan");
    assert!(
        plan.recommendations
            .iter()
            .all(|item| item.set_key == target_set)
    );
    let goblet = plan
        .recommendations
        .iter()
        .find(|item| item.slot == SlotKey::Goblet)
        .expect("goblet customization recommendation");
    assert_eq!(goblet.cost, 4);
    assert!(goblet.expected_gain > 0.0);
}

fn maxed_four_line(id: &str, slot: SlotKey, main: StatKey) -> Artifact {
    piece(
        id,
        FIVE_STAR_SET,
        slot,
        main,
        vec![
            substat("critRate_", 9.3, &[3.1, 3.1, 3.1]),
            substat("critDMG_", 12.4, &[6.2, 6.2]),
            substat("atk_", 9.4, &[4.7, 4.7]),
            substat("hp_", 9.4, &[4.7, 4.7]),
        ],
    )
}

fn maxed_three_line(id: &str, slot: SlotKey, main: StatKey) -> Artifact {
    piece(
        id,
        FIVE_STAR_SET,
        slot,
        main,
        vec![
            substat("critRate_", 6.2, &[3.1, 3.1]),
            substat("critDMG_", 12.4, &[6.2, 6.2]),
            substat("atk_", 9.4, &[4.7, 4.7]),
            substat("hp_", 9.4, &[4.7, 4.7]),
        ],
    )
}

#[test]
fn dust_plan_uses_slot_costs_progress_and_initial_four_filter() {
    let engine = ResourceEngine::baseline().expect("resource engine");
    let target = crit_target("hutao");
    let mut inventory = base_inventory();
    inventory.push(maxed_four_line(
        "dust-four",
        SlotKey::Goblet,
        StatKey::PyroDamageBonus,
    ));
    inventory.push(maxed_three_line(
        "dust-three",
        SlotKey::Goblet,
        StatKey::PyroDamageBonus,
    ));
    let plan = engine
        .plan_dust(&inventory, &target, 4, 0, true)
        .expect("filtered dust plan");
    assert!(plan.only_initial_four);
    assert_ne!(plan.recommendations.len(), 0);
    assert!(
        plan.recommendations
            .iter()
            .all(|item| item.artifact_id.as_str() != "dust-three")
    );
    assert!(
        plan.recommendations
            .iter()
            .any(|item| item.artifact_id.as_str() == "dust-four")
    );
    let unfiltered = engine
        .plan_dust(&inventory, &target, 4, 0, false)
        .expect("unfiltered dust plan");
    assert!(
        unfiltered
            .recommendations
            .iter()
            .any(|item| item.artifact_id.as_str() == "dust-three")
    );
    for recommendation in &plan.recommendations {
        assert_eq!(recommendation.dust_cost, dust_cost(recommendation.slot));
        assert_eq!(recommendation.initial_substat_count, 4);
        assert_eq!(recommendation.enhancement_rolls, 5);
        assert!(recommendation.enlightenment.crossed);
        assert_eq!(recommendation.enlightenment.guarantee, 3);
        assert_eq!(recommendation.enlightenment.progress_after, 0);
        assert_eq!(recommendation.enlightenment.stage_after, 1);
        assert!(recommendation.expected_gain > 0.0);
        assert!((0.0..=1.0).contains(&recommendation.improvement_probability));
        assert!(
            (recommendation.gain_per_cost
                - recommendation.expected_gain / f64::from(recommendation.dust_cost))
            .abs()
                < 1e-9
        );
    }
    let no_cross = engine
        .plan_dust(&inventory, &target, 0, 0, false)
        .expect("ordinary dust plan");
    assert!(
        no_cross
            .recommendations
            .iter()
            .all(|item| item.enlightenment.guarantee == BASE_DUST_GUARANTEE)
    );
}

#[test]
fn dust_takes_the_higher_of_original_and_reshaped_results() {
    let engine = ResourceEngine::baseline().expect("resource engine");
    let target = target_with_weights(
        "crit-only",
        &[("critRate_", 100), ("critDMG_", 100)],
        None,
        None,
    );
    // A maxed piece whose nine rolls are already all on crit substats reaches
    // the theoretical score cap, so any reshape can at best tie it.
    let perfect = piece(
        "perfect",
        FIVE_STAR_SET,
        SlotKey::Circlet,
        StatKey::CritRate,
        vec![
            substat("critDMG_", 46.8, &[7.8, 7.8, 7.8, 7.8, 7.8, 7.8]),
            substat("critRate_", 15.6, &[3.9, 3.9, 3.9, 3.9]),
            substat("hp_", 0.0, &[0.0]),
            substat("atk_", 0.0, &[0.0]),
        ],
    );
    let inventory = vec![
        piece(
            "flower",
            FIVE_STAR_SET,
            SlotKey::Flower,
            StatKey::Hp,
            vec![],
        ),
        piece("plume", FIVE_STAR_SET, SlotKey::Plume, StatKey::Atk, vec![]),
        piece(
            "sands",
            FIVE_STAR_SET,
            SlotKey::Sands,
            StatKey::AtkPercent,
            vec![],
        ),
        piece(
            "goblet",
            FIVE_STAR_SET,
            SlotKey::Goblet,
            StatKey::PyroDamageBonus,
            vec![],
        ),
        perfect,
    ];
    let plan = engine
        .plan_dust(&inventory, &target, 0, 0, false)
        .expect("perfect dust plan");
    assert!(
        plan.recommendations
            .iter()
            .all(|item| item.expected_gain <= EPSILON),
        "a reshape that cannot beat the original must score zero gain"
    );
}

#[test]
fn farm_plan_is_deterministic_and_honors_progress_and_cancellation() {
    let engine = ResourceEngine::baseline().expect("resource engine");
    let target = crit_target("hutao");
    let mut inventory = base_inventory();
    inventory.push(maxed_four_line(
        "dust-candidate",
        SlotKey::Goblet,
        StatKey::PyroDamageBonus,
    ));
    let request = FarmRequest {
        days: 2,
        daily_resin: 100,
        resin_per_run: 20,
        seed: 0x1234_5678,
        trials: 32,
        enlightenment_progress: 5,
        enlightenment_stage: 1,
        only_initial_four: false,
    };
    let progress_events = Cell::new(0_u32);
    let progress = |event: FarmProgress| {
        assert!((0.0..=1.0).contains(&event.fraction));
        progress_events.set(progress_events.get() + 1);
    };
    let control = FarmControl::new().with_progress(&progress);
    let first = engine
        .farm_plan(&inventory, &target, &request, &control)
        .expect("farm plan");
    let second = engine
        .farm_plan(&inventory, &target, &request, &control)
        .expect("repeat farm plan");
    assert_eq!(first, second);
    assert!(!first.cancelled);
    assert!(progress_events.get() >= 2);
    assert_eq!(first.runs, 10);
    assert!((first.expected_drops_per_trial - 10.65).abs() < 1e-9);
    assert!(
        (first.mean_drops_per_trial - first.expected_drops_per_trial).abs() < 1.5,
        "simulated mean {} vs theoretical {}",
        first.mean_drops_per_trial,
        first.expected_drops_per_trial
    );
    assert!((first.initial_four_ratio - 0.2).abs() < 0.12);
    assert_eq!(first.slot_diagnostics.len(), 5);
    assert_eq!(
        first
            .slot_diagnostics
            .iter()
            .map(|item| item.slot)
            .collect::<Vec<_>>(),
        SlotKey::ALL.to_vec()
    );
    assert!(first.natural.expected_gain >= 0.0);
    assert!((0.0..=1.0).contains(&first.natural.improvement_probability));
    assert!(first.slot_diagnostics.iter().all(|item| {
        item.expected_gain >= 0.0 && (0.0..=1.0).contains(&item.improvement_probability)
    }));
    assert_ne!(first.comparisons.len(), 0);
    let elixir = first
        .comparisons
        .iter()
        .find(|item| item.resource == ResourceKind::Elixir)
        .expect("elixir comparison");
    assert_eq!(elixir.set_key.as_str(), "GladiatorsFinale");
    assert!(
        first
            .comparisons
            .iter()
            .filter(|item| item.resource == ResourceKind::Dust)
            .all(|item| item.set_key.as_str() == FIVE_STAR_SET)
    );
    assert!(elixir.immediate_expected_gain > 0.0);
    assert!(elixir.after_expected_gain >= 0.0);
    assert!((0.0..=1.0).contains(&elixir.after_probability));
    assert!(
        (elixir.combined_expected_gain
            - (first.natural.expected_gain + elixir.after_expected_gain))
            .abs()
            < 1e-9
    );

    let cancel = AtomicBool::new(true);
    let cancelled = engine
        .farm_plan(
            &inventory,
            &target,
            &request,
            &FarmControl::new().with_cancel(&cancel),
        )
        .expect("cancelled farm plan");
    assert!(cancelled.cancelled);
    assert_eq!(cancelled.slot_diagnostics.len(), 5);
    assert_eq!(cancelled.comparisons.len(), 0);
}

#[test]
fn farm_main_stat_table_probabilities_are_normalized_per_slot() {
    for slot in SlotKey::ALL {
        let total: f64 = main_stat_drop_weights(*slot)
            .iter()
            .map(|(_, weight)| *weight)
            .sum();
        assert!(total > 0.0);
        assert!(
            main_stat_drop_weights(*slot)
                .iter()
                .all(|(_, weight)| *weight > 0.0)
        );
    }
    assert!(
        main_stat_drop_weights(SlotKey::Goblet)
            .iter()
            .any(|(stat, _)| *stat == StatKey::PyroDamageBonus)
    );
    assert!(
        main_stat_drop_weights(SlotKey::Circlet)
            .iter()
            .any(|(stat, _)| *stat == StatKey::CritRate)
    );
}

#[test]
fn farm_invalid_requests_are_rejected() {
    let engine = ResourceEngine::baseline().expect("resource engine");
    let target = crit_target("hutao");
    for request in [
        FarmRequest {
            days: 0,
            ..FarmRequest::default()
        },
        FarmRequest {
            daily_resin: 0,
            ..FarmRequest::default()
        },
        FarmRequest {
            resin_per_run: 0,
            ..FarmRequest::default()
        },
        FarmRequest {
            trials: 0,
            ..FarmRequest::default()
        },
        FarmRequest {
            enlightenment_progress: 6,
            ..FarmRequest::default()
        },
        FarmRequest {
            enlightenment_stage: 3,
            ..FarmRequest::default()
        },
    ] {
        assert!(
            engine
                .farm_plan(&base_inventory(), &target, &request, &FarmControl::new())
                .is_err()
        );
    }
}

#[test]
fn split_distribution_evaluation_matches_brute_force_convolution() {
    let base = BTreeMap::from([(0_i64, 0.25_f64), (700_000_i64, 0.75_f64)]);
    let upgrade = BTreeMap::from([
        (100_000_i64, 0.2_f64),
        (200_000_i64, 0.5_f64),
        (900_000_i64, 0.3_f64),
    ]);
    let split = SplitDistribution {
        base,
        upgrade: TailProfile::new(upgrade),
        shift_units: 0,
        states: 6,
    };
    let mut combined: BTreeMap<i64, f64> = BTreeMap::new();
    for (&base_units, &base_mass) in &split.base {
        for &(upgrade_units, upgrade_mass) in &split.upgrade.entries {
            *combined.entry(base_units + upgrade_units).or_insert(0.0) += base_mass * upgrade_mass;
        }
    }
    for (other, baseline, main_match) in [
        (0.0_f64, 40.0_f64, 1.0_f64),
        (120.0_f64, 52.0_f64, 0.8_f64),
        (240.0_f64, 76.0_f64, 1.0_f64),
    ] {
        let mut manual_expected = 0.0_f64;
        let mut manual_probability = 0.0_f64;
        for (&units, &mass) in &combined {
            let slot_score = normalized_slot_score(main_match, units as f64 / WEIGHT_SCALE);
            let new_score = (other + slot_score) / 5.0;
            let gain = (new_score - baseline).max(0.0);
            if gain > EPSILON {
                manual_expected += mass * gain;
                manual_probability += mass;
            }
        }
        let (expected, probability) = split.evaluate(other, baseline, main_match);
        assert!((expected - manual_expected).abs() < 1e-12);
        assert!((probability - manual_probability).abs() < 1e-12);
    }
}

#[test]
fn resource_enums_and_reports_round_trip_serde() {
    let plan = ElixirPlan {
        baseline_score: 50.0,
        recommendations: Vec::new(),
        evaluated_options: 0,
    };
    let encoded = serde_json::to_string(&plan).expect("serializes");
    let decoded: ElixirPlan = serde_json::from_str(&encoded).expect("deserializes");
    assert_eq!(decoded, plan);
    let request = FarmRequest::default();
    let encoded = serde_json::to_string(&request).expect("serializes");
    let decoded: FarmRequest = serde_json::from_str(&encoded).expect("deserializes");
    assert_eq!(decoded, request);
    let mut map = BTreeMap::new();
    map.insert("days", 30);
    let _ = map;
}
