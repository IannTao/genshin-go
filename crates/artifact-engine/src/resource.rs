//! Elixir, dust, enlightenment and long-horizon natural farming planning.
//!
//! The planner is a pure deterministic calculation layer over [`Artifact`]
//! snapshots and one [`BuildTarget`]. It reuses the scoring weights, tier
//! tables and optimal whole-set baseline objective already used by the
//! evaluation and enhancement engines, then compares candidate resource uses
//! against the baseline arithmetic:
//!
//! * **Sanctifying Elixir (祝圣之霜)**: customizes one 5★ artifact with a chosen
//!   main stat and two chosen substats, conditioned on at least two of the five
//!   enhancement rolls landing on the chosen pair. Slot costs are
//!   `1 / 1 / 2 / 4 / 3`. The plan reports `E[max(0, F(I ∪ {X}) - F(I))]`,
//!   `P(Δ > 0)` and the gain per elixir.
//! * **Dust of Enlightenment (启圣之尘)**: reshapes one maxed artifact by
//!   redistributing its enhancement rolls across its four substats with two
//!   locked substats guaranteed at least `2 / 3 / 3 / 4` hits. The account-wide
//!   enlightenment progress advances one point per dust spent and cycles
//!   `3 → 3 → 4` guarantees after every six-dust threshold, applying the
//!   crossed threshold to the current operation. Slot costs are `1 / 1 / 2 / 2 /
//!   2`. Reshaping compares `(I \ {i}) ∪ {X}` against the original inventory and
//!   takes the higher result, so a worse outcome scores zero gain while still
//!   consuming dust.
//! * **H-day natural farming**: simulates `floor(H * r / 20)` domain runs,
//!   each yielding one guaranteed piece plus an extra piece with probability
//!   `0.065`, real main-stat probabilities, weighted-without-replacement
//!   substats, `0.2` initial four-line chance, and four equally likely tiers.
//!   It reports natural expected gain and probability, independent per-slot
//!   opportunity diagnostics, and immediate-versus-after-farming marginal
//!   resource comparisons with a deterministic seed, progress callback and
//!   cooperative cancellation.

#![expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    reason = "fixed-point probability distributions and planning projections use bounded scalar grids and intentionally grouped report fields"
)]

use std::collections::BTreeMap;

use genshin_data::{
    entities::Rarity,
    keys::{ArtifactSetKey, SlotKey, StatKey},
};
use serde::{Deserialize, Serialize};

use crate::{
    builds::{BuildTarget, SetConstraint},
    enhance::{UNKNOWN_FOURTH_WEIGHTS, substat_selection_weight},
    error::EngineError,
    model::{Artifact, ArtifactId, ArtifactSubstat, MAX_ARTIFACT_LEVEL},
    optimizer::CancellationToken,
    scoring::{FULL_SUBSTAT_ROLLS, MAIN_STAT_SCORE_SHARE, SUBSTAT_SCORE_SHARE, ScoringEngine},
};

/// Six-dust threshold between enlightenment guarantee nodes.
pub const ENLIGHTENMENT_THRESHOLD: u32 = 6;

/// Guarantee hit floor of the three enlightenment nodes in cycle order.
pub const ENLIGHTENMENT_GUARANTEES: [u8; 3] = [3, 3, 4];

/// Ordinary dust reshape guarantee floor before a node is crossed.
pub const BASE_DUST_GUARANTEE: u8 = 2;

/// Elixir custom artifact guarantee floor among its chosen pair.
pub const ELIXIR_BASE_GUARANTEE: u8 = 2;

/// Extra artifact probability for each 20-resin domain settlement.
pub const FARM_EXTRA_DROP_RATE: f64 = 0.065;

/// Probability that a dropped 5★ artifact starts with four substats.
pub const FARM_INITIAL_FOUR_RATE: f64 = 0.2;

/// Default resin cost of one domain run.
pub const FARM_DEFAULT_RESIN_PER_RUN: u32 = 20;

/// Default deterministic seed for the farming comparison.
pub const FARM_DEFAULT_SEED: u64 = 0x293E_11D0_5EED;

/// Default simulated trial count for the farming comparison.
pub const FARM_DEFAULT_TRIALS: u32 = 96;

const WEIGHT_SCALE: f64 = 100_000.0;
const EPSILON: f64 = 1e-9;
const MAX_ELIXIR_PAIRS: usize = 8;
const MAX_DUST_CANDIDATES: usize = 64;

const MAIN_WEIGHTS_FLOWER: [(StatKey, f64); 1] = [(StatKey::Hp, 1.0)];
const MAIN_WEIGHTS_PLUME: [(StatKey, f64); 1] = [(StatKey::Atk, 1.0)];
const MAIN_WEIGHTS_SANDS: [(StatKey, f64); 5] = [
    (StatKey::HpPercent, 26.68),
    (StatKey::AtkPercent, 26.68),
    (StatKey::DefPercent, 26.68),
    (StatKey::ElementalMastery, 4.0),
    (StatKey::EnergyRecharge, 10.0),
];
const MAIN_WEIGHTS_GOBLET: [(StatKey, f64); 12] = [
    (StatKey::HpPercent, 19.27),
    (StatKey::AtkPercent, 19.27),
    (StatKey::DefPercent, 19.27),
    (StatKey::ElementalMastery, 2.5),
    (StatKey::PyroDamageBonus, 5.0),
    (StatKey::HydroDamageBonus, 5.0),
    (StatKey::AnemoDamageBonus, 5.0),
    (StatKey::ElectroDamageBonus, 5.0),
    (StatKey::DendroDamageBonus, 5.0),
    (StatKey::CryoDamageBonus, 5.0),
    (StatKey::GeoDamageBonus, 5.0),
    (StatKey::PhysicalDamageBonus, 5.0),
];
const MAIN_WEIGHTS_CIRCLET: [(StatKey, f64); 7] = [
    (StatKey::HpPercent, 22.0),
    (StatKey::AtkPercent, 22.0),
    (StatKey::DefPercent, 22.0),
    (StatKey::ElementalMastery, 4.0),
    (StatKey::CritRate, 10.0),
    (StatKey::CritDamage, 10.0),
    (StatKey::HealingBonus, 10.0),
];

/// Returns the real main-stat drop weight table for one slot.
pub fn main_stat_drop_weights(slot: SlotKey) -> &'static [(StatKey, f64)] {
    match slot {
        SlotKey::Flower => &MAIN_WEIGHTS_FLOWER,
        SlotKey::Plume => &MAIN_WEIGHTS_PLUME,
        SlotKey::Sands => &MAIN_WEIGHTS_SANDS,
        SlotKey::Goblet => &MAIN_WEIGHTS_GOBLET,
        SlotKey::Circlet => &MAIN_WEIGHTS_CIRCLET,
    }
}

/// Returns the elixir cost for one slot (`1 / 1 / 2 / 4 / 3`).
pub const fn elixir_cost(slot: SlotKey) -> u32 {
    match slot {
        SlotKey::Flower | SlotKey::Plume => 1,
        SlotKey::Sands => 2,
        SlotKey::Goblet => 4,
        SlotKey::Circlet => 3,
    }
}

/// Returns the dust cost for one slot (`1 / 1 / 2 / 2 / 2`).
pub const fn dust_cost(slot: SlotKey) -> u32 {
    match slot {
        SlotKey::Flower | SlotKey::Plume => 1,
        SlotKey::Sands | SlotKey::Goblet | SlotKey::Circlet => 2,
    }
}

/// One dust reshape's enlightenment progress transition and guarantee floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnlightenmentStep {
    /// Progress numerator before the operation, `0..=5`.
    pub progress_before: u8,
    /// Guarantee node before the operation, `0..=2`.
    pub stage_before: u8,
    /// Dust consumed by this operation, either `1` or `2`.
    pub dust_cost: u32,
    /// Progress numerator after the operation, wrapping past a threshold.
    pub progress_after: u8,
    /// Guarantee node after the operation, cycling `0 → 1 → 2 → 0`.
    pub stage_after: u8,
    /// Whether this operation crossed the six-dust threshold.
    pub crossed: bool,
    /// Guarantee hit floor applied to this reshape operation.
    pub guarantee: u8,
}

/// Advances account-wide enlightenment progress by one reshape cost.
pub fn advance_enlightenment(
    progress: u8,
    stage: u8,
    dust_cost: u32,
) -> Result<EnlightenmentStep, EngineError> {
    if progress > 5 {
        return Err(EngineError::InvalidConfig(
            "enlightenment_progress must be in 0..=5".into(),
        ));
    }
    if stage > 2 {
        return Err(EngineError::InvalidConfig(
            "enlightenment_stage must be in 0..=2".into(),
        ));
    }
    if !(1..=2).contains(&dust_cost) {
        return Err(EngineError::InvalidConfig(
            "dust_cost must be 1 or 2".into(),
        ));
    }
    let raw = u32::from(progress).saturating_add(dust_cost);
    let crossed = raw >= ENLIGHTENMENT_THRESHOLD;
    let (progress_after, stage_after, guarantee) = if crossed {
        let guarantee = ENLIGHTENMENT_GUARANTEES[usize::from(stage)];
        (
            u8::try_from(raw - ENLIGHTENMENT_THRESHOLD).unwrap_or(0),
            (stage + 1) % 3,
            guarantee,
        )
    } else {
        (u8::try_from(raw).unwrap_or(5), stage, BASE_DUST_GUARANTEE)
    };
    Ok(EnlightenmentStep {
        progress_before: progress,
        stage_before: stage,
        dust_cost,
        progress_after,
        stage_after,
        crossed,
        guarantee,
    })
}

/// Returns the guarantee floor that the next crossed threshold would grant.
pub fn next_enlightenment_guarantee(stage: u8) -> u8 {
    ENLIGHTENMENT_GUARANTEES[usize::from(stage.min(2))]
}

/// One recommended elixir customization.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElixirRecommendation {
    /// Target slot to customize.
    pub slot: SlotKey,
    /// Artifact set crafted for the target constraint.
    pub set_key: ArtifactSetKey,
    /// Chosen main stat.
    pub main_stat: StatKey,
    /// Chosen guaranteed substat pair.
    pub substats: [StatKey; 2],
    /// Elixir cost of the slot.
    pub cost: u32,
    /// `E[max(0, F(I ∪ {X}) - F(I))]` in set score points.
    pub expected_gain: f64,
    /// `P(F(I ∪ {X}) > F(I))`.
    pub improvement_probability: f64,
    /// Expected gain per elixir spent.
    pub gain_per_cost: f64,
    /// Number of weighted-roll states in the exact distribution.
    pub distribution_states: usize,
}

/// Complete elixir plan for one target and inventory.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElixirPlan {
    /// Current whole-set optimal score `F(I)` on the same scoring scale.
    pub baseline_score: f64,
    /// Positive-gain recommendations sorted by gain per elixir.
    pub recommendations: Vec<ElixirRecommendation>,
    /// Number of slot and substat-pair options evaluated.
    pub evaluated_options: u32,
}

/// One recommended dust reshape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DustRecommendation {
    /// Candidate maxed artifact identity.
    pub artifact_id: ArtifactId,
    /// Artifact set key.
    pub set_key: ArtifactSetKey,
    /// Artifact slot.
    pub slot: SlotKey,
    /// Preserved main stat.
    pub main_stat: StatKey,
    /// Four current substats of the candidate artifact.
    pub source_substats: Vec<StatKey>,
    /// Recommended locked substat pair.
    pub locked_substats: [StatKey; 2],
    /// Initial substat count inferred from captured rolls, `3` or `4`.
    pub initial_substat_count: u8,
    /// Enhancement roll count redistributed by the reshape (`5` or `4`).
    pub enhancement_rolls: u8,
    /// Dust cost of the slot.
    pub dust_cost: u32,
    /// Enlightenment progress transition and applied guarantee.
    pub enlightenment: EnlightenmentStep,
    /// `E[max(0, max(F(I), F((I \ {i}) ∪ {X})) - F(I))]`.
    pub expected_gain: f64,
    /// `P(F((I \ {i}) ∪ {X}) > F(I))`.
    pub improvement_probability: f64,
    /// Expected gain per dust spent.
    pub gain_per_cost: f64,
    /// Number of weighted-roll states in the exact distribution.
    pub distribution_states: usize,
}

/// Complete dust reshape plan for one target, inventory and progress state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DustPlan {
    /// Current whole-set optimal score `F(I)` on the same scoring scale.
    pub baseline_score: f64,
    /// Current enlightenment progress numerator `0..=5`.
    pub progress: u8,
    /// Current enlightenment guarantee node `0..=2`.
    pub stage: u8,
    /// Whether candidates were filtered to initial four-substat artifacts.
    pub only_initial_four: bool,
    /// Positive-gain candidate recommendations sorted by gain per dust.
    pub recommendations: Vec<DustRecommendation>,
    /// Number of eligible maxed artifacts inspected before potential pruning.
    pub evaluated_artifacts: u32,
    /// Number of artifact and lock-pair combinations evaluated exactly.
    pub evaluated_pairs: u32,
}

/// Progress phase reported by the long-horizon farming comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FarmPhase {
    /// Computing immediate resource baselines.
    Preparing,
    /// Generating deterministic drop trials.
    Simulating,
    /// Comparing immediate and post-farming resource gains.
    Comparing,
    /// All trials and comparisons finished.
    Finished,
}

/// One progress snapshot emitted during the long-horizon comparison.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmProgress {
    /// Current phase.
    pub phase: FarmPhase,
    /// Completed simulation trials.
    pub completed_trials: u32,
    /// Total simulation trials.
    pub total_trials: u32,
    /// Overall normalized progress in `0..=1`.
    pub fraction: f64,
}

/// Inputs for the deterministic H-day natural farming comparison.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FarmRequest {
    /// Horizon in days `H`.
    pub days: u32,
    /// Average daily resin input `r`.
    pub daily_resin: u32,
    /// Resin cost of one domain run.
    pub resin_per_run: u32,
    /// Deterministic simulation seed.
    pub seed: u64,
    /// Number of simulated trials.
    pub trials: u32,
    /// Current enlightenment progress numerator `0..=5`.
    pub enlightenment_progress: u8,
    /// Current enlightenment guarantee node `0..=2`.
    pub enlightenment_stage: u8,
    /// Whether dust comparison candidates only include initial four-line artifacts.
    pub only_initial_four: bool,
}

impl Default for FarmRequest {
    fn default() -> Self {
        Self {
            days: 30,
            daily_resin: 180,
            resin_per_run: FARM_DEFAULT_RESIN_PER_RUN,
            seed: FARM_DEFAULT_SEED,
            trials: FARM_DEFAULT_TRIALS,
            enlightenment_progress: 0,
            enlightenment_stage: 0,
            only_initial_four: false,
        }
    }
}

impl FarmRequest {
    /// Validates horizon, resin assumptions, trial count and progress state.
    pub fn validate(&self) -> Result<(), EngineError> {
        if self.days == 0 {
            return Err(EngineError::InvalidConfig("days must be positive".into()));
        }
        if self.daily_resin == 0 {
            return Err(EngineError::InvalidConfig(
                "daily_resin must be positive".into(),
            ));
        }
        if self.resin_per_run == 0 {
            return Err(EngineError::InvalidConfig(
                "resin_per_run must be positive".into(),
            ));
        }
        if self.trials == 0 {
            return Err(EngineError::InvalidConfig("trials must be positive".into()));
        }
        if self.enlightenment_progress > 5 {
            return Err(EngineError::InvalidConfig(
                "enlightenment_progress must be in 0..=5".into(),
            ));
        }
        if self.enlightenment_stage > 2 {
            return Err(EngineError::InvalidConfig(
                "enlightenment_stage must be in 0..=2".into(),
            ));
        }
        Ok(())
    }

    /// Returns the expected settlement count `floor(H * r / resin_per_run)`.
    pub fn run_count(&self) -> u64 {
        let base = u64::from(self.days).saturating_mul(u64::from(self.daily_resin));
        base / u64::from(self.resin_per_run.max(1))
    }
}

/// Cancellation token and progress callback for the farming comparison.
pub struct FarmControl<'a> {
    cancel: Option<&'a dyn CancellationToken>,
    progress: Option<&'a dyn Fn(FarmProgress)>,
}

impl<'a> FarmControl<'a> {
    /// Creates a control handle with neither cancellation nor progress.
    pub const fn new() -> Self {
        Self {
            cancel: None,
            progress: None,
        }
    }

    /// Attaches a cooperative cancellation token.
    #[must_use]
    pub fn with_cancel(mut self, token: &'a dyn CancellationToken) -> Self {
        self.cancel = Some(token);
        self
    }

    /// Attaches a progress callback invoked from the simulating thread.
    #[must_use]
    pub fn with_progress(mut self, callback: &'a dyn Fn(FarmProgress)) -> Self {
        self.progress = Some(callback);
        self
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.is_some_and(CancellationToken::is_cancelled)
    }

    fn emit(&self, phase: FarmPhase, completed_trials: u32, total_trials: u32, fraction: f64) {
        if let Some(callback) = self.progress {
            callback(FarmProgress {
                phase,
                completed_trials,
                total_trials,
                fraction: fraction.clamp(0.0, 1.0),
            });
        }
    }
}

impl Default for FarmControl<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// Natural farming expected gain and improvement probability.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmNaturalOutcome {
    /// `E[max(0, F(I ∪ D_H) - F(I))]`.
    pub expected_gain: f64,
    /// `P(F(I ∪ D_H) > F(I))`.
    pub improvement_probability: f64,
    /// Mean post-farming whole-set score across trials.
    pub mean_score: f64,
}

/// Independent opportunity diagnostic for drops of one single slot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmSlotDiagnostic {
    /// Diagnosed artifact slot.
    pub slot: SlotKey,
    /// Expected whole-set gain if only that slot received future drops.
    pub expected_gain: f64,
    /// Probability that drops of only that slot improve today's best set.
    pub improvement_probability: f64,
}

/// Resource kind in an immediate-versus-post-farming comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResourceKind {
    /// Sanctifying Elixir customization.
    Elixir,
    /// Dust of Enlightenment reshape.
    Dust,
}

/// Marginal comparison of spending one resource now versus after farming.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmComparison {
    /// Resource kind compared.
    pub resource: ResourceKind,
    /// Cost of the recommended operation.
    pub cost: u32,
    /// Candidate slot.
    pub slot: SlotKey,
    /// Artifact set of the recommended customization or reshape.
    pub set_key: ArtifactSetKey,
    /// Chosen pair of substats.
    pub locked_substats: Vec<StatKey>,
    /// Candidate artifact identity for dust reshaping, when applicable.
    pub artifact_id: Option<ArtifactId>,
    /// Expected marginal gain if the resource is spent immediately.
    pub immediate_expected_gain: f64,
    /// Improvement probability if the resource is spent immediately.
    pub immediate_probability: f64,
    /// Expected marginal gain if the resource is spent after farming `H` days.
    pub after_expected_gain: f64,
    /// Improvement probability if the resource is spent after farming `H` days.
    pub after_probability: f64,
    /// Expected total gain from farming first and then spending the resource.
    pub combined_expected_gain: f64,
}

/// Complete deterministic H-day farming comparison result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmPlan {
    /// Whether cooperative cancellation interrupted the simulation.
    pub cancelled: bool,
    /// Horizon in days `H`.
    pub days: u32,
    /// Average daily resin input `r`.
    pub daily_resin: u32,
    /// Resin cost of one domain settlement.
    pub resin_per_run: u32,
    /// Settlement count `K = floor(H * r / resin_per_run)`.
    pub runs: u64,
    /// Deterministic seed used for every trial.
    pub seed: u64,
    /// Number of simulated trials.
    pub trials: u32,
    /// Theoretical mean drops per trial, `1.065 * K`.
    pub expected_drops_per_trial: f64,
    /// Simulated mean drops per trial.
    pub mean_drops_per_trial: f64,
    /// Simulated fraction of drops with four initial substats.
    pub initial_four_ratio: f64,
    /// Baseline whole-set optimal score `F(I)`.
    pub baseline_score: f64,
    /// Natural farming outcome.
    pub natural: FarmNaturalOutcome,
    /// Five independent per-slot opportunity diagnostics.
    pub slot_diagnostics: Vec<FarmSlotDiagnostic>,
    /// Immediate-versus-after-farming resource comparisons.
    pub comparisons: Vec<FarmComparison>,
}

/// Deterministic scalar engine for elixir, dust and farming plans.
#[derive(Clone, Debug)]
pub struct ResourceEngine {
    scoring: ScoringEngine,
}

impl ResourceEngine {
    /// Wraps one prepared scoring engine.
    pub fn new(scoring: ScoringEngine) -> Self {
        Self { scoring }
    }

    /// Builds an engine with the checked-in baseline scoring tables.
    pub fn baseline() -> Result<Self, EngineError> {
        Ok(Self::new(ScoringEngine::baseline()?))
    }

    /// Returns the scoring engine used for slot and baseline evaluation.
    pub fn scoring(&self) -> &ScoringEngine {
        &self.scoring
    }

    /// Plans elixir customizations for one target and inventory.
    pub fn plan_elixir(
        &self,
        inventory: &[Artifact],
        target: &BuildTarget,
    ) -> Result<ElixirPlan, EngineError> {
        target.validate()?;
        let options = self.options_from_inventory(inventory, target)?;
        let baseline = best_options_score(&options, &target.set_constraint).unwrap_or(0.0);
        let craft_sets = craft_set_keys(target)?;
        let mut cache = DistributionCache::default();
        let mut recommendations = Vec::new();
        let mut evaluated_options = 0_u32;
        for slot in SlotKey::ALL {
            let slot_index = slot_index(*slot);
            let Some(main_stat) = best_main_stat(target, *slot) else {
                continue;
            };
            let pairs = preferred_pairs(target, main_stat);
            let cost = elixir_cost(*slot);
            for pair in pairs {
                evaluated_options = evaluated_options.saturating_add(1);
                let distribution = elixir_split_distribution(
                    &self.scoring,
                    &mut cache,
                    target,
                    main_stat,
                    pair,
                    5,
                )?;
                let states = distribution.states;
                let mut best: Option<(f64, f64, ArtifactSetKey, usize)> = None;
                for set_key in &craft_sets {
                    let Some(other) =
                        best_other_score(&options, slot_index, set_key, &target.set_constraint)
                    else {
                        continue;
                    };
                    let (expected_gain, probability) = distribution.evaluate(other, baseline, 1.0);
                    let replace = best.as_ref().is_none_or(|current| {
                        expected_gain > current.0 + EPSILON
                            || ((expected_gain - current.0).abs() <= EPSILON
                                && probability > current.1 + EPSILON)
                    });
                    if replace {
                        best = Some((expected_gain, probability, set_key.clone(), states));
                    }
                }
                if let Some((expected_gain, probability, set_key, states)) = best
                    && expected_gain > EPSILON
                {
                    recommendations.push(ElixirRecommendation {
                        slot: *slot,
                        set_key,
                        main_stat,
                        substats: pair,
                        cost,
                        expected_gain,
                        improvement_probability: probability.clamp(0.0, 1.0),
                        gain_per_cost: expected_gain / f64::from(cost),
                        distribution_states: states,
                    });
                }
            }
        }
        recommendations.sort_by(|left, right| {
            right
                .gain_per_cost
                .total_cmp(&left.gain_per_cost)
                .then_with(|| right.expected_gain.total_cmp(&left.expected_gain))
                .then_with(|| slot_index(left.slot).cmp(&slot_index(right.slot)))
                .then_with(|| left.substats.cmp(&right.substats))
        });
        Ok(ElixirPlan {
            baseline_score: baseline,
            recommendations,
            evaluated_options,
        })
    }

    /// Plans dust reshapes for one target, inventory and enlightenment state.
    pub fn plan_dust(
        &self,
        inventory: &[Artifact],
        target: &BuildTarget,
        progress: u8,
        stage: u8,
        only_initial_four: bool,
    ) -> Result<DustPlan, EngineError> {
        target.validate()?;
        let _ = advance_enlightenment(progress, stage, 1)?;
        let options = self.options_from_inventory(inventory, target)?;
        let baseline = best_options_score(&options, &target.set_constraint).unwrap_or(0.0);
        let mut cache = DistributionCache::default();
        let mut eligible = Vec::new();
        for artifact in inventory {
            if artifact.rarity != 5
                || artifact.level < MAX_ARTIFACT_LEVEL
                || artifact.substats.len() != 4
                || !ownership_eligible(artifact, target)
                || target.main_stat_weight(artifact.slot, artifact.main_stat) == 0
            {
                continue;
            }
            artifact.validate()?;
            let initial_count = artifact.upgrade_state().initial_substat_count;
            if only_initial_four && initial_count != 4 {
                continue;
            }
            let enhancement_rolls = if initial_count == 4 { 5 } else { 4 };
            let dust_cost = dust_cost(artifact.slot);
            let step = advance_enlightenment(progress, stage, dust_cost)?;
            let slot_index = slot_index(artifact.slot);
            let Some(other) = best_other_score(
                &options,
                slot_index,
                &artifact.set_key,
                &target.set_constraint,
            ) else {
                continue;
            };
            let main_match = main_match_for(target, artifact.slot, artifact.main_stat);
            let keys_and_base = artifact_substat_base(&self.scoring, target, artifact)?;
            let keys = keys_and_base.0;
            let base_units = keys_and_base.1;
            let max_weight = keys
                .iter()
                .map(|key| target.substat_weight(*key))
                .max()
                .unwrap_or(0);
            let max_units = base_units.saturating_add(
                i64::from(enhancement_rolls)
                    .saturating_mul(i64::from(max_weight))
                    .saturating_mul(1_000),
            );
            let max_slot = normalized_slot_score(main_match, max_units as f64 / WEIGHT_SCALE);
            let upper_gain = ((other + max_slot) / 5.0 - baseline).max(0.0);
            if upper_gain <= EPSILON {
                continue;
            }
            eligible.push((
                upper_gain,
                artifact.clone(),
                initial_count,
                step,
                keys,
                base_units,
            ));
        }
        let evaluated_artifacts = u32::try_from(eligible.len()).unwrap_or(u32::MAX);
        eligible.sort_by(|left, right| {
            right
                .0
                .total_cmp(&left.0)
                .then_with(|| left.1.id.cmp(&right.1.id))
        });
        eligible.truncate(MAX_DUST_CANDIDATES);
        let mut recommendations = Vec::new();
        let mut evaluated_pairs = 0_u32;
        for (_, artifact, initial_count, step, keys, base_units) in eligible {
            let enhancement_rolls = if initial_count == 4 { 5 } else { 4 };
            let slot_index = slot_index(artifact.slot);
            let Some(other) = best_other_score(
                &options,
                slot_index,
                &artifact.set_key,
                &target.set_constraint,
            ) else {
                continue;
            };
            let main_match = main_match_for(target, artifact.slot, artifact.main_stat);
            let mut best: Option<(DustRecommendation, usize)> = None;
            for first in 0..keys.len() {
                for second in (first + 1)..keys.len() {
                    evaluated_pairs = evaluated_pairs.saturating_add(1);
                    let mut locked = [keys[first], keys[second]];
                    locked.sort_unstable();
                    let upgrades = upgrade_distribution(
                        &self.scoring,
                        &mut cache,
                        target,
                        keys,
                        locked,
                        enhancement_rolls,
                        step.guarantee,
                    )?;
                    let split = SplitDistribution::from_dust(upgrades, base_units);
                    let states = split.states;
                    let (expected_gain, probability) = split.evaluate(other, baseline, main_match);
                    let replace = best.as_ref().is_none_or(|current| {
                        expected_gain > current.0.expected_gain + EPSILON
                            || ((expected_gain - current.0.expected_gain).abs() <= EPSILON
                                && probability > current.0.improvement_probability + EPSILON)
                    });
                    if replace && expected_gain > EPSILON {
                        best = Some((
                            DustRecommendation {
                                artifact_id: artifact.id.clone(),
                                set_key: artifact.set_key.clone(),
                                slot: artifact.slot,
                                main_stat: artifact.main_stat,
                                source_substats: keys.to_vec(),
                                locked_substats: locked,
                                initial_substat_count: initial_count,
                                enhancement_rolls,
                                dust_cost: dust_cost(artifact.slot),
                                enlightenment: step,
                                expected_gain,
                                improvement_probability: probability.clamp(0.0, 1.0),
                                gain_per_cost: expected_gain / f64::from(dust_cost(artifact.slot)),
                                distribution_states: states,
                            },
                            states,
                        ));
                    }
                }
            }
            if let Some((recommendation, _)) = best {
                recommendations.push(recommendation);
            }
        }
        recommendations.sort_by(|left, right| {
            right
                .gain_per_cost
                .total_cmp(&left.gain_per_cost)
                .then_with(|| right.expected_gain.total_cmp(&left.expected_gain))
                .then_with(|| left.artifact_id.cmp(&right.artifact_id))
                .then_with(|| left.locked_substats.cmp(&right.locked_substats))
        });
        Ok(DustPlan {
            baseline_score: baseline,
            progress,
            stage,
            only_initial_four,
            recommendations,
            evaluated_artifacts,
            evaluated_pairs,
        })
    }

    /// Runs the deterministic H-day natural farming comparison.
    pub fn farm_plan(
        &self,
        inventory: &[Artifact],
        target: &BuildTarget,
        request: &FarmRequest,
        control: &FarmControl<'_>,
    ) -> Result<FarmPlan, EngineError> {
        request.validate()?;
        target.validate()?;
        let options = self.options_from_inventory(inventory, target)?;
        let baseline = best_options_score(&options, &target.set_constraint).unwrap_or(0.0);
        let runs = request.run_count();
        let expected_drops_per_trial = runs as f64 * (1.0 + FARM_EXTRA_DROP_RATE);
        control.emit(FarmPhase::Preparing, 0, request.trials, 0.0);
        if control.is_cancelled() {
            return Ok(cancelled_farm_plan(
                request,
                runs,
                baseline,
                expected_drops_per_trial,
            ));
        }

        let elixir_plan = self.plan_elixir(inventory, target)?;
        let dust_plan = self.plan_dust(
            inventory,
            target,
            request.enlightenment_progress,
            request.enlightenment_stage,
            request.only_initial_four,
        )?;
        let mut comparison_cache = DistributionCache::default();
        let mut comparisons_prep = Vec::new();
        if let Some(rec) = elixir_plan.recommendations.first() {
            let distribution = elixir_split_distribution(
                &self.scoring,
                &mut comparison_cache,
                target,
                rec.main_stat,
                rec.substats,
                5,
            )?;
            comparisons_prep.push(ComparisonPrep {
                resource: ResourceKind::Elixir,
                cost: rec.cost,
                slot: rec.slot,
                locked_substats: rec.substats.to_vec(),
                artifact_id: None,
                set_key: rec.set_key.clone(),
                main_match: 1.0,
                distribution,
                immediate_expected_gain: rec.expected_gain,
                immediate_probability: rec.improvement_probability,
            });
        }
        if let Some(rec) = dust_plan.recommendations.first()
            && let Some(artifact) = inventory
                .iter()
                .find(|artifact| artifact.id == rec.artifact_id)
        {
            let keys_and_base = artifact_substat_base(&self.scoring, target, artifact)?;
            let keys = keys_and_base.0;
            let base_units = keys_and_base.1;
            let upgrades = upgrade_distribution(
                &self.scoring,
                &mut comparison_cache,
                target,
                keys,
                rec.locked_substats,
                rec.enhancement_rolls,
                rec.enlightenment.guarantee,
            )?;
            let distribution = SplitDistribution::from_dust(upgrades, base_units);
            comparisons_prep.push(ComparisonPrep {
                resource: ResourceKind::Dust,
                cost: rec.dust_cost,
                slot: rec.slot,
                locked_substats: rec.locked_substats.to_vec(),
                artifact_id: Some(rec.artifact_id.clone()),
                set_key: rec.set_key.clone(),
                main_match: main_match_for(target, rec.slot, rec.main_stat),
                distribution,
                immediate_expected_gain: rec.expected_gain,
                immediate_probability: rec.improvement_probability,
            });
        }

        let tables = DropTables::new(&self.scoring, target)?;
        let mut rng = SplitMix64::new(request.seed);
        let mut total_drops = 0_u64;
        let mut initial_four_drops = 0_u64;
        let mut natural_gain_sum = 0.0_f64;
        let mut natural_probability_sum = 0.0_f64;
        let mut after_score_sum = 0.0_f64;
        let mut slot_gain_sum = [0.0_f64; 5];
        let mut slot_probability_sum = [0.0_f64; 5];
        let mut comparison_after_gain = vec![0.0_f64; comparisons_prep.len()];
        let mut comparison_after_probability = vec![0.0_f64; comparisons_prep.len()];
        let completed_trials;
        let mut completed = 0_u32;
        loop {
            if completed >= request.trials {
                completed_trials = completed;
                break;
            }
            if control.is_cancelled() {
                return Ok(cancelled_farm_plan(
                    request,
                    runs,
                    baseline,
                    expected_drops_per_trial,
                ));
            }
            let mut trial_options = options;
            let mut slot_drops = [DropBest::default(); 5];
            let mut processed_runs = 0_u64;
            for _ in 0..runs {
                if processed_runs.is_multiple_of(512) && control.is_cancelled() {
                    return Ok(cancelled_farm_plan(
                        request,
                        runs,
                        baseline,
                        expected_drops_per_trial,
                    ));
                }
                processed_runs = processed_runs.saturating_add(1);
                let guaranteed = generate_drop(&mut rng, target, &tables);
                record_drop(
                    &mut trial_options,
                    &mut slot_drops,
                    target,
                    &guaranteed,
                    &mut total_drops,
                    &mut initial_four_drops,
                );
                if rng.next_f64() < FARM_EXTRA_DROP_RATE {
                    let extra = generate_drop(&mut rng, target, &tables);
                    record_drop(
                        &mut trial_options,
                        &mut slot_drops,
                        target,
                        &extra,
                        &mut total_drops,
                        &mut initial_four_drops,
                    );
                }
            }
            let after_score = best_options_score(&trial_options, &target.set_constraint);
            let after_value = after_score.unwrap_or(0.0);
            after_score_sum += after_value;
            let gain = (after_value - baseline).max(0.0);
            natural_gain_sum += gain;
            if gain > EPSILON {
                natural_probability_sum += 1.0;
            }
            for (index, _slot) in SlotKey::ALL.iter().enumerate() {
                let mut single = options;
                merge_drop_best(&mut single[index], slot_drops[index]);
                let single_score =
                    best_options_score(&single, &target.set_constraint).unwrap_or(0.0);
                let single_gain = (single_score - baseline).max(0.0);
                slot_gain_sum[index] += single_gain;
                if single_gain > EPSILON {
                    slot_probability_sum[index] += 1.0;
                }
            }
            for (index, prep) in comparisons_prep.iter().enumerate() {
                let Some(other) = best_other_score(
                    &trial_options,
                    slot_index(prep.slot),
                    &prep.set_key,
                    &target.set_constraint,
                ) else {
                    continue;
                };
                let (expected_gain, probability) =
                    prep.distribution
                        .evaluate(other, after_value, prep.main_match);
                comparison_after_gain[index] += expected_gain;
                if probability > EPSILON {
                    comparison_after_probability[index] += probability;
                }
            }
            completed += 1;
            let fraction = 0.05 + 0.85 * (f64::from(completed) / f64::from(request.trials));
            control.emit(FarmPhase::Simulating, completed, request.trials, fraction);
        }
        control.emit(FarmPhase::Comparing, completed_trials, request.trials, 0.95);
        if control.is_cancelled() {
            return Ok(cancelled_farm_plan(
                request,
                runs,
                baseline,
                expected_drops_per_trial,
            ));
        }
        let trials_f = f64::from(completed_trials.max(1));
        let natural = FarmNaturalOutcome {
            expected_gain: natural_gain_sum / trials_f,
            improvement_probability: (natural_probability_sum / trials_f).clamp(0.0, 1.0),
            mean_score: after_score_sum / trials_f,
        };
        let slot_diagnostics = SlotKey::ALL
            .iter()
            .enumerate()
            .map(|(index, slot)| FarmSlotDiagnostic {
                slot: *slot,
                expected_gain: slot_gain_sum[index] / trials_f,
                improvement_probability: (slot_probability_sum[index] / trials_f).clamp(0.0, 1.0),
            })
            .collect();
        let comparisons = comparisons_prep
            .into_iter()
            .enumerate()
            .map(|(index, prep)| FarmComparison {
                resource: prep.resource,
                cost: prep.cost,
                slot: prep.slot,
                set_key: prep.set_key,
                locked_substats: prep.locked_substats,
                artifact_id: prep.artifact_id,
                immediate_expected_gain: prep.immediate_expected_gain,
                immediate_probability: prep.immediate_probability,
                after_expected_gain: comparison_after_gain[index] / trials_f,
                after_probability: (comparison_after_probability[index] / trials_f).clamp(0.0, 1.0),
                combined_expected_gain: natural.expected_gain
                    + comparison_after_gain[index] / trials_f,
            })
            .collect();
        let drops_f = total_drops.max(1) as f64;
        let mean_drops_per_trial = total_drops as f64 / trials_f;
        let initial_four_ratio = initial_four_drops as f64 / drops_f;
        control.emit(FarmPhase::Finished, completed_trials, request.trials, 1.0);
        Ok(FarmPlan {
            cancelled: false,
            days: request.days,
            daily_resin: request.daily_resin,
            resin_per_run: request.resin_per_run,
            runs,
            seed: request.seed,
            trials: completed_trials,
            expected_drops_per_trial,
            mean_drops_per_trial,
            initial_four_ratio,
            baseline_score: baseline,
            natural,
            slot_diagnostics,
            comparisons,
        })
    }

    fn options_from_inventory(
        &self,
        inventory: &[Artifact],
        target: &BuildTarget,
    ) -> Result<[SlotOptions; 5], EngineError> {
        let mut options = [SlotOptions::default(); 5];
        let uncapped = uncapped_target(target);
        for artifact in inventory {
            if !ownership_eligible(artifact, target) {
                continue;
            }
            if target.main_stat_weight(artifact.slot, artifact.main_stat) == 0 {
                continue;
            }
            artifact.validate()?;
            let score = self.scoring.score_artifact(artifact, &uncapped)?;
            let index = slot_index(artifact.slot);
            let category = set_category_for(&target.set_constraint, &artifact.set_key);
            update_slot_options(&mut options[index], category, score.normalized_score);
        }
        Ok(options)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct SlotOptions {
    any: Option<f64>,
    primary: Option<f64>,
    secondary: Option<f64>,
}

fn update_option(cell: &mut Option<f64>, value: f64) {
    if cell.is_none_or(|current| value > current) {
        *cell = Some(value);
    }
}

fn update_slot_options(options: &mut SlotOptions, category: SetSlotCategory, score: f64) {
    update_option(&mut options.any, score);
    match category {
        SetSlotCategory::Any => {}
        SetSlotCategory::Primary => update_option(&mut options.primary, score),
        SetSlotCategory::Secondary => update_option(&mut options.secondary, score),
    }
}

#[derive(Clone, Copy)]
enum SetSlotCategory {
    Any,
    Primary,
    Secondary,
}

fn set_category_for(constraint: &SetConstraint, set_key: &ArtifactSetKey) -> SetSlotCategory {
    match constraint {
        SetConstraint::Any => SetSlotCategory::Any,
        SetConstraint::FourPiece { set_key: target } => {
            if set_key == target {
                SetSlotCategory::Primary
            } else {
                SetSlotCategory::Any
            }
        }
        SetConstraint::TwoPlusTwo { first, second } => {
            if set_key == first {
                SetSlotCategory::Primary
            } else if set_key == second {
                SetSlotCategory::Secondary
            } else {
                SetSlotCategory::Any
            }
        }
    }
}

fn constraint_satisfied(constraint: &SetConstraint, primary: u8, secondary: u8) -> bool {
    match constraint {
        SetConstraint::Any => true,
        SetConstraint::FourPiece { .. } => primary >= 4,
        SetConstraint::TwoPlusTwo { .. } => primary >= 2 && secondary >= 2,
    }
}

fn search_options(
    options: &[SlotOptions; 5],
    constraint: &SetConstraint,
    index: usize,
    sum: f64,
    primary: u8,
    secondary: u8,
    best: &mut Option<f64>,
) {
    if index == options.len() {
        if constraint_satisfied(constraint, primary, secondary)
            && best.is_none_or(|current| sum > current)
        {
            *best = Some(sum);
        }
        return;
    }
    let slot = &options[index];
    if let Some(score) = slot.any {
        search_options(
            options,
            constraint,
            index + 1,
            sum + score,
            primary,
            secondary,
            best,
        );
    }
    if let Some(score) = slot.primary {
        search_options(
            options,
            constraint,
            index + 1,
            sum + score,
            primary.saturating_add(1),
            secondary,
            best,
        );
    }
    if let Some(score) = slot.secondary {
        search_options(
            options,
            constraint,
            index + 1,
            sum + score,
            primary,
            secondary.saturating_add(1),
            best,
        );
    }
}

fn best_options_score(options: &[SlotOptions; 5], constraint: &SetConstraint) -> Option<f64> {
    let mut best = None;
    search_options(options, constraint, 0, 0.0, 0, 0, &mut best);
    best.map(|sum| sum / 5.0)
}

fn raw_options_sum(options: &[SlotOptions; 5], constraint: &SetConstraint) -> Option<f64> {
    let mut best = None;
    search_options(options, constraint, 0, 0.0, 0, 0, &mut best);
    best
}

fn best_other_score(
    options: &[SlotOptions; 5],
    slot: usize,
    set_key: &ArtifactSetKey,
    constraint: &SetConstraint,
) -> Option<f64> {
    let mut forced = *options;
    let (primary, secondary) = match constraint {
        SetConstraint::Any => (false, false),
        SetConstraint::FourPiece { set_key: target } => (set_key == target, false),
        SetConstraint::TwoPlusTwo { first, second } => (set_key == first, set_key == second),
    };
    forced[slot] = SlotOptions {
        any: Some(0.0),
        primary: primary.then_some(0.0),
        secondary: secondary.then_some(0.0),
    };
    raw_options_sum(&forced, constraint)
}

fn slot_index(slot: SlotKey) -> usize {
    SlotKey::ALL
        .iter()
        .position(|candidate| *candidate == slot)
        .unwrap_or(0)
}

fn ownership_eligible(artifact: &Artifact, target: &BuildTarget) -> bool {
    artifact.location.is_none() || artifact.location.as_ref() == Some(&target.character_key)
}

fn uncapped_target(target: &BuildTarget) -> BuildTarget {
    let mut cloned = target.clone();
    cloned.crit_rate_cap = None;
    cloned.energy_recharge_min = None;
    cloned
}

fn best_main_stat(target: &BuildTarget, slot: SlotKey) -> Option<StatKey> {
    let mut best: Option<(StatKey, u8)> = None;
    for preference in &target.main_stat_weights {
        if preference.slot != slot || preference.weight == 0 {
            continue;
        }
        if best.is_none_or(|(_, weight)| preference.weight > weight) {
            best = Some((preference.stat, preference.weight));
        }
    }
    best.map(|(stat, _)| stat)
}

fn main_match_for(target: &BuildTarget, slot: SlotKey, stat: StatKey) -> f64 {
    let max_weight = target.max_main_stat_weight(slot);
    if max_weight == 0 {
        return 0.0;
    }
    f64::from(target.main_stat_weight(slot, stat)) / f64::from(max_weight)
}

fn craft_set_keys(target: &BuildTarget) -> Result<Vec<ArtifactSetKey>, EngineError> {
    match &target.set_constraint {
        SetConstraint::FourPiece { set_key } => Ok(vec![set_key.clone()]),
        SetConstraint::TwoPlusTwo { first, second } => Ok(vec![first.clone(), second.clone()]),
        SetConstraint::Any => Ok(vec![ArtifactSetKey::from_key("GladiatorsFinale")?]),
    }
}

fn preferred_pairs(target: &BuildTarget, main_stat: StatKey) -> Vec<[StatKey; 2]> {
    let mut positive: Vec<(StatKey, u8, usize)> = Vec::new();
    let mut all: Vec<(StatKey, u8, usize)> = Vec::new();
    for (index, (key, _)) in UNKNOWN_FOURTH_WEIGHTS.iter().enumerate() {
        if *key == main_stat {
            continue;
        }
        let weight = target.substat_weight(*key);
        all.push((*key, weight, index));
        if weight > 0 {
            positive.push((*key, weight, index));
        }
    }
    positive.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.2.cmp(&right.2)));
    all.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.2.cmp(&right.2)));
    let pool = if positive.len() >= 2 { positive } else { all };
    let mut pairs: Vec<(u32, u32, [StatKey; 2])> = Vec::new();
    for first in 0..pool.len() {
        for second in (first + 1)..pool.len() {
            let left = pool[first];
            let right = pool[second];
            let sum = u32::from(left.1).saturating_add(u32::from(right.1));
            let product = u32::from(left.1).saturating_mul(u32::from(right.1));
            if sum == 0 {
                continue;
            }
            let mut pair = [left.0, right.0];
            pair.sort_unstable();
            pairs.push((sum, product, pair));
        }
    }
    pairs.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| right.1.cmp(&left.1))
            .then_with(|| left.2.cmp(&right.2))
    });
    pairs.truncate(MAX_ELIXIR_PAIRS);
    pairs.into_iter().map(|(_, _, pair)| pair).collect()
}

fn normalized_slot_score(main_match: f64, weighted_rolls: f64) -> f64 {
    let ratio = (weighted_rolls / FULL_SUBSTAT_ROLLS).clamp(0.0, 1.0);
    (MAIN_STAT_SCORE_SHARE * main_match + SUBSTAT_SCORE_SHARE * ratio) * 100.0
}

fn tier_values(scoring: &ScoringEngine, stat: StatKey) -> Result<Vec<f64>, EngineError> {
    Ok(scoring.substat_reference(Rarity::Five, stat)?.tiers.clone())
}

fn roll_weight_units(
    scoring: &ScoringEngine,
    target: &BuildTarget,
    stat: StatKey,
    value: f64,
) -> Result<i64, EngineError> {
    let reference = scoring.substat_reference(Rarity::Five, stat)?;
    if reference.max <= 0.0 {
        return Err(EngineError::MissingTier {
            table: "artifactSubStats",
            key: format!("5:{stat}"),
        });
    }
    let weight = f64::from(target.substat_weight(stat)) / 100.0;
    let units = (value / reference.max).clamp(0.0, 1.0) * weight * WEIGHT_SCALE;
    Ok(units.round() as i64)
}

fn value_weight_units(
    scoring: &ScoringEngine,
    target: &BuildTarget,
    stat: StatKey,
    value: f64,
) -> Result<i64, EngineError> {
    let reference = scoring.substat_reference(Rarity::Five, stat)?;
    if reference.max <= 0.0 {
        return Err(EngineError::MissingTier {
            table: "artifactSubStats",
            key: format!("5:{stat}"),
        });
    }
    let weight = f64::from(target.substat_weight(stat)) / 100.0;
    let units = (value / reference.max).max(0.0) * weight * WEIGHT_SCALE;
    Ok(units.round() as i64)
}

#[derive(Default)]
struct DistributionCache {
    single: BTreeMap<StatKey, BTreeMap<i64, f64>>,
    pair_power: BTreeMap<([StatKey; 2], u8), BTreeMap<i64, f64>>,
}

fn convolve_maps(left: &BTreeMap<i64, f64>, right: &BTreeMap<i64, f64>) -> BTreeMap<i64, f64> {
    let mut result: BTreeMap<i64, f64> = BTreeMap::new();
    for (&left_units, &left_mass) in left {
        if left_mass <= 0.0 {
            continue;
        }
        for (&right_units, &right_mass) in right {
            if right_mass <= 0.0 {
                continue;
            }
            *result
                .entry(left_units.saturating_add(right_units))
                .or_insert(0.0) += left_mass * right_mass;
        }
    }
    result
}

fn merge_weighted(target: &mut BTreeMap<i64, f64>, source: &BTreeMap<i64, f64>, weight: f64) {
    if weight <= 0.0 {
        return;
    }
    for (&units, &mass) in source {
        *target.entry(units).or_insert(0.0) += mass * weight;
    }
}

fn normalize_map(map: &mut BTreeMap<i64, f64>) -> Result<(), EngineError> {
    let total: f64 = map.values().sum();
    if total <= EPSILON {
        return Err(EngineError::InvalidConfig(
            "probability distribution is empty".into(),
        ));
    }
    for mass in map.values_mut() {
        *mass /= total;
    }
    Ok(())
}

fn single_roll_distribution(
    scoring: &ScoringEngine,
    cache: &mut DistributionCache,
    target: &BuildTarget,
    stat: StatKey,
) -> Result<BTreeMap<i64, f64>, EngineError> {
    if let Some(found) = cache.single.get(&stat) {
        return Ok(found.clone());
    }
    let tiers = tier_values(scoring, stat)?;
    if tiers.is_empty() {
        return Err(EngineError::MissingTier {
            table: "artifactSubStats",
            key: format!("5:{stat}"),
        });
    }
    let probability = 1.0 / tiers.len() as f64;
    let mut distribution: BTreeMap<i64, f64> = BTreeMap::new();
    for value in &tiers {
        let units = roll_weight_units(scoring, target, stat, *value)?;
        *distribution.entry(units).or_insert(0.0) += probability;
    }
    cache.single.insert(stat, distribution.clone());
    Ok(distribution)
}

fn pair_one_roll_distribution(
    scoring: &ScoringEngine,
    cache: &mut DistributionCache,
    target: &BuildTarget,
    pair: [StatKey; 2],
) -> Result<BTreeMap<i64, f64>, EngineError> {
    let left = single_roll_distribution(scoring, cache, target, pair[0])?;
    let right = single_roll_distribution(scoring, cache, target, pair[1])?;
    let mut distribution: BTreeMap<i64, f64> = BTreeMap::new();
    merge_weighted(&mut distribution, &left, 0.5);
    merge_weighted(&mut distribution, &right, 0.5);
    Ok(distribution)
}

fn pair_power_distribution(
    scoring: &ScoringEngine,
    cache: &mut DistributionCache,
    target: &BuildTarget,
    pair: [StatKey; 2],
    rolls: u8,
) -> Result<BTreeMap<i64, f64>, EngineError> {
    let mut sorted = pair;
    sorted.sort_unstable();
    let key = (sorted, rolls);
    if let Some(found) = cache.pair_power.get(&key) {
        return Ok(found.clone());
    }
    let one = pair_one_roll_distribution(scoring, cache, target, sorted)?;
    let mut distribution: BTreeMap<i64, f64> = BTreeMap::from([(0_i64, 1.0_f64)]);
    for _ in 0..rolls {
        distribution = convolve_maps(&distribution, &one);
    }
    cache.pair_power.insert(key, distribution.clone());
    Ok(distribution)
}

fn binomial_conditioned_hits(rolls: u8, minimum: u8) -> Result<Vec<(u8, f64)>, EngineError> {
    if minimum > rolls {
        return Err(EngineError::InvalidConfig(
            "guarantee cannot exceed enhancement rolls".into(),
        ));
    }
    let mut weights = Vec::new();
    let mut total = 0.0_f64;
    for hits in minimum..=rolls {
        let weight = binomial(rolls, hits) as f64;
        total += weight;
        weights.push((hits, weight));
    }
    if total <= EPSILON {
        return Err(EngineError::InvalidConfig(
            "guarantee leaves no reachable outcomes".into(),
        ));
    }
    Ok(weights
        .into_iter()
        .map(|(hits, weight)| (hits, weight / total))
        .collect())
}

fn binomial(n: u8, k: u8) -> u64 {
    let mut result = 1_u64;
    let mut index = 0_u8;
    while index < k {
        result = result.saturating_mul(u64::from(n.saturating_sub(index))) / u64::from(index + 1);
        index = index.saturating_add(1);
    }
    result
}

fn upgrade_distribution(
    scoring: &ScoringEngine,
    cache: &mut DistributionCache,
    target: &BuildTarget,
    keys: [StatKey; 4],
    locked: [StatKey; 2],
    rolls: u8,
    guarantee: u8,
) -> Result<BTreeMap<i64, f64>, EngineError> {
    if !locked.iter().all(|key| keys.contains(key)) {
        return Err(EngineError::InvalidConfig(
            "locked substats must belong to the artifact".into(),
        ));
    }
    let mut locked_pair = locked;
    locked_pair.sort_unstable();
    let other: Vec<StatKey> = keys
        .iter()
        .copied()
        .filter(|key| !locked_pair.contains(key))
        .collect();
    if other.len() != 2 {
        return Err(EngineError::InvalidConfig(
            "four distinct substats are required for a reshape".into(),
        ));
    }
    let other_pair = [other[0], other[1]];
    let hit_mix = binomial_conditioned_hits(rolls, guarantee)?;
    let mut result: BTreeMap<i64, f64> = BTreeMap::new();
    for (hits, probability) in hit_mix {
        let locked_power = pair_power_distribution(scoring, cache, target, locked_pair, hits)?;
        let other_power =
            pair_power_distribution(scoring, cache, target, other_pair, rolls - hits)?;
        let combined = convolve_maps(&locked_power, &other_power);
        merge_weighted(&mut result, &combined, probability);
    }
    normalize_map(&mut result)?;
    Ok(result)
}

fn elixir_extra_key_marginals(main_stat: StatKey, pair: [StatKey; 2]) -> Vec<(StatKey, f64)> {
    let remaining: Vec<(StatKey, u8)> = UNKNOWN_FOURTH_WEIGHTS
        .iter()
        .filter(|(key, _)| *key != main_stat && *key != pair[0] && *key != pair[1])
        .map(|(key, _)| (*key, substat_selection_weight(*key)))
        .collect();
    let total_weight: f64 = remaining.iter().map(|(_, weight)| f64::from(*weight)).sum();
    remaining
        .iter()
        .map(|(key, weight)| {
            let own = f64::from(*weight);
            let mut appears = own / total_weight;
            for (other_key, other_weight) in &remaining {
                if other_key == key {
                    continue;
                }
                let other = f64::from(*other_weight);
                let denominator = total_weight - other;
                if denominator > 0.0 {
                    appears += other / total_weight * own / denominator;
                }
            }
            (*key, appears)
        })
        .collect()
}

fn elixir_extra_base_distribution(
    scoring: &ScoringEngine,
    cache: &mut DistributionCache,
    target: &BuildTarget,
    main_stat: StatKey,
    pair: [StatKey; 2],
) -> Result<BTreeMap<i64, f64>, EngineError> {
    let remaining: Vec<(StatKey, f64)> = UNKNOWN_FOURTH_WEIGHTS
        .iter()
        .filter(|(key, _)| *key != main_stat && *key != pair[0] && *key != pair[1])
        .map(|(key, _)| (*key, f64::from(substat_selection_weight(*key))))
        .collect();
    let total_weight: f64 = remaining.iter().map(|(_, weight)| *weight).sum();
    if total_weight <= 0.0 {
        return Err(EngineError::InvalidConfig(
            "no substats remain for elixir customization".into(),
        ));
    }
    let mut distribution: BTreeMap<i64, f64> = BTreeMap::new();
    for (first_index, (first, first_weight)) in remaining.iter().enumerate() {
        for (second_index, (second, second_weight)) in remaining.iter().enumerate() {
            if first_index == second_index {
                continue;
            }
            let denominator = total_weight - first_weight;
            if denominator <= 0.0 {
                continue;
            }
            let probability = first_weight / total_weight * second_weight / denominator;
            if probability <= 0.0 {
                continue;
            }
            let first_dist = single_roll_distribution(scoring, cache, target, *first)?;
            let second_dist = single_roll_distribution(scoring, cache, target, *second)?;
            let combined = convolve_maps(&first_dist, &second_dist);
            merge_weighted(&mut distribution, &combined, probability);
        }
    }
    normalize_map(&mut distribution)?;
    Ok(distribution)
}

fn elixir_extra_upgrade_distribution(
    scoring: &ScoringEngine,
    cache: &mut DistributionCache,
    target: &BuildTarget,
    main_stat: StatKey,
    pair: [StatKey; 2],
    rolls: u8,
) -> Result<BTreeMap<i64, f64>, EngineError> {
    let marginals = elixir_extra_key_marginals(main_stat, pair);
    let mut one_roll: BTreeMap<i64, f64> = BTreeMap::new();
    for (key, probability) in marginals {
        let single = single_roll_distribution(scoring, cache, target, key)?;
        merge_weighted(&mut one_roll, &single, 0.5 * probability);
    }
    let mut distribution: BTreeMap<i64, f64> = BTreeMap::from([(0_i64, 1.0_f64)]);
    for _ in 0..rolls {
        distribution = convolve_maps(&distribution, &one_roll);
    }
    Ok(distribution)
}

fn elixir_split_distribution(
    scoring: &ScoringEngine,
    cache: &mut DistributionCache,
    target: &BuildTarget,
    main_stat: StatKey,
    pair: [StatKey; 2],
    rolls: u8,
) -> Result<SplitDistribution, EngineError> {
    let locked_left = single_roll_distribution(scoring, cache, target, pair[0])?;
    let locked_right = single_roll_distribution(scoring, cache, target, pair[1])?;
    let locked_base = convolve_maps(&locked_left, &locked_right);
    let extra_base = elixir_extra_base_distribution(scoring, cache, target, main_stat, pair)?;
    let base = convolve_maps(&locked_base, &extra_base);
    let hit_mix = binomial_conditioned_hits(rolls, ELIXIR_BASE_GUARANTEE)?;
    let mut upgrades: BTreeMap<i64, f64> = BTreeMap::new();
    for (hits, probability) in hit_mix {
        let locked_power = pair_power_distribution(scoring, cache, target, pair, hits)?;
        let extra_power = elixir_extra_upgrade_distribution(
            scoring,
            cache,
            target,
            main_stat,
            pair,
            rolls - hits,
        )?;
        let combined = convolve_maps(&locked_power, &extra_power);
        merge_weighted(&mut upgrades, &combined, probability);
    }
    normalize_map(&mut upgrades)?;
    let upgrade_len = upgrades.len();
    Ok(SplitDistribution {
        states: base.len().saturating_mul(upgrade_len),
        base,
        upgrade: TailProfile::new(upgrades),
        shift_units: 0,
    })
}

struct TailProfile {
    entries: Vec<(i64, f64)>,
    prefix_prob: Vec<f64>,
    prefix_units: Vec<f64>,
}

impl TailProfile {
    fn new(map: BTreeMap<i64, f64>) -> Self {
        let mut entries = Vec::with_capacity(map.len());
        let mut prefix_prob = Vec::with_capacity(map.len() + 1);
        let mut prefix_units = Vec::with_capacity(map.len() + 1);
        prefix_prob.push(0.0);
        prefix_units.push(0.0);
        for (units, mass) in map {
            if mass <= 0.0 {
                continue;
            }
            entries.push((units, mass));
            let previous_prob = prefix_prob.last().copied().unwrap_or(0.0);
            let previous_units = prefix_units.last().copied().unwrap_or(0.0);
            prefix_prob.push(previous_prob + mass);
            prefix_units.push(previous_units + units as f64 * mass);
        }
        Self {
            entries,
            prefix_prob,
            prefix_units,
        }
    }
}

struct SplitDistribution {
    base: BTreeMap<i64, f64>,
    upgrade: TailProfile,
    shift_units: i64,
    states: usize,
}

impl SplitDistribution {
    fn from_dust(upgrades: BTreeMap<i64, f64>, shift_units: i64) -> Self {
        let states = upgrades.len();
        Self {
            base: BTreeMap::from([(0_i64, 1.0_f64)]),
            upgrade: TailProfile::new(upgrades),
            shift_units,
            states,
        }
    }

    fn evaluate(&self, other_slots_score: f64, baseline_score: f64, main_match: f64) -> (f64, f64) {
        let min_slot = 30.0 * main_match;
        let max_slot = min_slot + 70.0;
        let threshold_slot = 5.0 * baseline_score - other_slots_score;
        if threshold_slot >= max_slot - EPSILON {
            return (0.0, 0.0);
        }
        let threshold_rolls = if threshold_slot <= min_slot {
            0.0
        } else {
            (threshold_slot - min_slot) / 70.0 * FULL_SUBSTAT_ROLLS
        };
        let constant = (other_slots_score + min_slot) / 5.0 - baseline_score;
        let slope = 70.0 / (FULL_SUBSTAT_ROLLS * 5.0);
        let max_gain = ((other_slots_score + max_slot) / 5.0 - baseline_score).max(0.0);
        let entries = &self.upgrade.entries;
        let len = entries.len();
        let mut expected_gain = 0.0_f64;
        let mut probability = 0.0_f64;
        for (&base_units, &base_mass) in &self.base {
            if base_mass <= 0.0 {
                continue;
            }
            let offset = base_units.saturating_add(self.shift_units);
            let linear_start = entries.partition_point(|(units, _)| {
                let total = offset.saturating_add(*units) as f64 / WEIGHT_SCALE;
                total <= threshold_rolls + 1e-12
            });
            let sat_start = entries.partition_point(|(units, _)| {
                let total = offset.saturating_add(*units) as f64 / WEIGHT_SCALE;
                total < FULL_SUBSTAT_ROLLS - 1e-12
            });
            let linear_end = sat_start.min(len);
            let mut trial_expected = 0.0_f64;
            let mut trial_probability = 0.0_f64;
            if linear_end > linear_start {
                let prob =
                    self.upgrade.prefix_prob[linear_end] - self.upgrade.prefix_prob[linear_start];
                let unit_shift = offset as f64 * prob;
                let unit_sum = self.upgrade.prefix_units[linear_end]
                    - self.upgrade.prefix_units[linear_start]
                    + unit_shift;
                trial_expected += constant * prob + slope * (unit_sum / WEIGHT_SCALE);
                trial_probability += prob;
            }
            if linear_end < len && max_gain > EPSILON {
                let prob = self.upgrade.prefix_prob[len] - self.upgrade.prefix_prob[linear_end];
                trial_expected += max_gain * prob;
                trial_probability += prob;
            }
            expected_gain += base_mass * trial_expected;
            probability += base_mass * trial_probability;
        }
        (expected_gain.max(0.0), probability.clamp(0.0, 1.0))
    }
}

fn artifact_substat_base(
    scoring: &ScoringEngine,
    target: &BuildTarget,
    artifact: &Artifact,
) -> Result<([StatKey; 4], i64), EngineError> {
    let mut keys = [
        artifact.substats[0].key,
        artifact.substats[1].key,
        artifact.substats[2].key,
        artifact.substats[3].key,
    ];
    keys.sort_unstable();
    let initial_count = artifact.upgrade_state().initial_substat_count;
    let expected_line_rolls = if initial_count == 4 {
        9.0 / 4.0
    } else {
        8.0 / 4.0
    };
    let mut base_units = 0_i64;
    for substat in &artifact.substats {
        let base = initial_substat_value(substat, expected_line_rolls);
        base_units =
            base_units.saturating_add(value_weight_units(scoring, target, substat.key, base)?);
    }
    Ok((keys, base_units))
}

fn initial_substat_value(substat: &ArtifactSubstat, expected_line_rolls: f64) -> f64 {
    if let Some(first) = substat
        .rolls
        .first()
        .filter(|value| value.is_finite() && **value >= 0.0)
    {
        return *first;
    }
    if let Some(initial) = substat
        .initial_value
        .filter(|value| value.is_finite() && *value >= 0.0)
    {
        return initial;
    }
    if substat.value.is_finite() && substat.value >= 0.0 {
        return substat.value / expected_line_rolls.max(1.0);
    }
    0.0
}

struct ComparisonPrep {
    resource: ResourceKind,
    cost: u32,
    slot: SlotKey,
    locked_substats: Vec<StatKey>,
    artifact_id: Option<ArtifactId>,
    set_key: ArtifactSetKey,
    main_match: f64,
    distribution: SplitDistribution,
    immediate_expected_gain: f64,
    immediate_probability: f64,
}

fn cancelled_farm_plan(
    request: &FarmRequest,
    runs: u64,
    baseline: f64,
    expected_drops_per_trial: f64,
) -> FarmPlan {
    FarmPlan {
        cancelled: true,
        days: request.days,
        daily_resin: request.daily_resin,
        resin_per_run: request.resin_per_run,
        runs,
        seed: request.seed,
        trials: 0,
        expected_drops_per_trial,
        mean_drops_per_trial: 0.0,
        initial_four_ratio: 0.0,
        baseline_score: baseline,
        natural: FarmNaturalOutcome::default(),
        slot_diagnostics: SlotKey::ALL
            .iter()
            .map(|slot| FarmSlotDiagnostic {
                slot: *slot,
                expected_gain: 0.0,
                improvement_probability: 0.0,
            })
            .collect(),
        comparisons: Vec::new(),
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct DropBest {
    any: Option<f64>,
    primary: Option<f64>,
    secondary: Option<f64>,
}

fn record_drop(
    options: &mut [SlotOptions; 5],
    slot_drops: &mut [DropBest; 5],
    target: &BuildTarget,
    drop: &GeneratedDrop,
    total_drops: &mut u64,
    initial_four_drops: &mut u64,
) {
    *total_drops = total_drops.saturating_add(1);
    if drop.initial_four {
        *initial_four_drops = initial_four_drops.saturating_add(1);
    }
    let Some(score) = drop.score else {
        return;
    };
    let index = slot_index(drop.slot);
    let category = drop_category(&target.set_constraint, drop.is_primary);
    update_slot_options(&mut options[index], category, score);
    update_drop_best(&mut slot_drops[index], category, score);
}

fn drop_category(constraint: &SetConstraint, is_primary: bool) -> SetSlotCategory {
    match constraint {
        SetConstraint::Any => SetSlotCategory::Any,
        SetConstraint::FourPiece { .. } => {
            if is_primary {
                SetSlotCategory::Primary
            } else {
                SetSlotCategory::Any
            }
        }
        SetConstraint::TwoPlusTwo { .. } => {
            if is_primary {
                SetSlotCategory::Primary
            } else {
                SetSlotCategory::Secondary
            }
        }
    }
}

fn update_drop_best(best: &mut DropBest, category: SetSlotCategory, score: f64) {
    update_option(&mut best.any, score);
    match category {
        SetSlotCategory::Any => {}
        SetSlotCategory::Primary => update_option(&mut best.primary, score),
        SetSlotCategory::Secondary => update_option(&mut best.secondary, score),
    }
}

fn merge_drop_best(options: &mut SlotOptions, best: DropBest) {
    if let Some(score) = best.any {
        update_option(&mut options.any, score);
    }
    if let Some(score) = best.primary {
        update_option(&mut options.primary, score);
    }
    if let Some(score) = best.secondary {
        update_option(&mut options.secondary, score);
    }
}

#[derive(Clone, Copy)]
struct SubstatPoolEntry {
    key: StatKey,
    weight: u8,
    tier_units: [i64; 4],
}

struct DropTables {
    entries: Vec<SubstatPoolEntry>,
}

impl DropTables {
    fn new(scoring: &ScoringEngine, target: &BuildTarget) -> Result<Self, EngineError> {
        let mut entries = Vec::with_capacity(UNKNOWN_FOURTH_WEIGHTS.len());
        for (key, _) in UNKNOWN_FOURTH_WEIGHTS {
            let tiers = tier_values(scoring, key)?;
            let mut tier_units = [0_i64; 4];
            for (index, slot) in tier_units.iter_mut().enumerate() {
                if let Some(value) = tiers.get(index % tiers.len().max(1)) {
                    *slot = roll_weight_units(scoring, target, key, *value)?;
                }
            }
            entries.push(SubstatPoolEntry {
                key,
                weight: substat_selection_weight(key),
                tier_units,
            });
        }
        Ok(Self { entries })
    }
}

struct GeneratedDrop {
    slot: SlotKey,
    is_primary: bool,
    initial_four: bool,
    score: Option<f64>,
}

fn choose_main_stat(rng: &mut SplitMix64, slot: SlotKey) -> StatKey {
    let table = main_stat_drop_weights(slot);
    let total: f64 = table.iter().map(|(_, weight)| *weight).sum();
    let mut roll = rng.next_f64() * total;
    for (stat, weight) in table {
        if roll < *weight {
            return *stat;
        }
        roll -= *weight;
    }
    table.last().map_or(StatKey::Hp, |(stat, _)| *stat)
}

fn generate_drop(rng: &mut SplitMix64, target: &BuildTarget, tables: &DropTables) -> GeneratedDrop {
    let slot = SlotKey::ALL[random_index(rng, SlotKey::ALL.len())];
    let main_stat = choose_main_stat(rng, slot);
    let initial_four = rng.next_f64() < FARM_INITIAL_FOUR_RATE;
    let is_primary = rng.next_f64() < 0.5;
    let max_weight = target.max_main_stat_weight(slot);
    let main_match = if max_weight == 0 {
        0.0
    } else {
        f64::from(target.main_stat_weight(slot, main_stat)) / f64::from(max_weight)
    };
    if main_match <= 0.0 {
        return GeneratedDrop {
            slot,
            is_primary,
            initial_four,
            score: None,
        };
    }
    let mut available: Vec<usize> = (0..tables.entries.len())
        .filter(|index| tables.entries[*index].key != main_stat)
        .collect();
    let mut chosen: Vec<usize> = Vec::with_capacity(4);
    let initial_count = if initial_four { 4 } else { 3 };
    for _ in 0..initial_count {
        let position = pick_weighted_position(rng, &tables.entries, &available);
        let index = available.remove(position);
        chosen.push(index);
    }
    if !initial_four {
        let position = pick_weighted_position(rng, &tables.entries, &available);
        let index = available.remove(position);
        chosen.push(index);
    }
    let mut units = 0_i64;
    for &index in &chosen {
        let tier = random_index(rng, 4);
        units = units.saturating_add(tables.entries[index].tier_units[tier]);
    }
    let upgrade_rolls = if initial_four { 5 } else { 4 };
    for _ in 0..upgrade_rolls {
        let index = chosen[random_index(rng, 4)];
        let tier = random_index(rng, 4);
        units = units.saturating_add(tables.entries[index].tier_units[tier]);
    }
    let weighted = units as f64 / WEIGHT_SCALE;
    let score = normalized_slot_score(main_match, weighted);
    GeneratedDrop {
        slot,
        is_primary,
        initial_four,
        score: Some(score),
    }
}

fn pick_weighted_position(
    rng: &mut SplitMix64,
    entries: &[SubstatPoolEntry],
    available: &[usize],
) -> usize {
    let total: u32 = available
        .iter()
        .map(|index| u32::from(entries[*index].weight))
        .sum();
    if total == 0 || available.is_empty() {
        return 0;
    }
    let mut roll = rng.next_f64() * f64::from(total);
    for (position, &index) in available.iter().enumerate() {
        let weight = f64::from(entries[index].weight);
        if roll < weight {
            return position;
        }
        roll -= weight;
    }
    available.len().saturating_sub(1)
}

fn random_index(rng: &mut SplitMix64, len: usize) -> usize {
    if len <= 1 {
        return 0;
    }
    ((rng.next_f64() * len as f64) as usize).min(len - 1)
}

struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        value ^ (value >> 31)
    }

    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / 9_007_199_254_740_992.0)
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "resource fixtures and assertions fail fast with their context"
)]
mod tests;
