//! Discrete-convolution sequential enhancement prediction engine.
//!
//! The engine predicts the exact +20 substat distribution of an unmaxed
//! artifact from the captured `rolls`, `initial_value`, and
//! `unactivated_substats`, then compares every outcome against each enabled
//! character's max-level baseline set score `F(I)` computed by the
//! branch-and-bound optimizer in [`crate::optimizer`].
//!
//! # Mathematical model
//!
//! * Every normal +4 checkpoint rolls one of the four active substats with
//!   probability `1/4`, and one of the stat's display-unit tiers with
//!   probability `1 / tier_count` (four equal tiers for 5★ artifacts).
//! * A three-substat artifact activates its fourth substat on its first
//!   enhancement. Captured `unactivated_substats` fix that key (and its initial
//!   value when present); external snapshots without them enumerate the fourth
//!   key with the game's substat selection weights after excluding the main stat
//!   and the three active keys.
//! * The remaining checkpoints are folded with exact discrete convolution over
//!   a deterministic fixed-point grid (`1e-5` weighted effective rolls). The
//!   probabilities are never sampled; every outcome bucket carries its exact
//!   probability mass and the buckets sum to `1.0`.
//! * Whole-set comparison reuses the optimizer baseline and re-selects the
//!   remaining four slots for every legal 4+1 / 2+2 off-piece arrangement, so a
//!   candidate is scored against the true best set containing that artifact.
//! * When the character has no complete max-level baseline, no synthetic gain
//!   is invented: the prediction reports a standalone starter probability
//!   instead.
//!
//! The engine supports cooperative cancellation through the optimizer's
//! [`CancellationToken`], excludes a per-round `excluded_ids` set without
//! touching lock or inventory state, and merges one artifact across every
//! applicable character target.

#![expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::too_many_lines,
    clippy::type_complexity,
    clippy::needless_pass_by_value,
    reason = "fixed-point convolution keys use bounded i64 grids; linear analysis pipelines and cache tables stay together for readability"
)]

use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

use genshin_data::{
    entities::Rarity,
    keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey},
};
use serde::{Deserialize, Serialize};

use crate::{
    builds::{BuildTarget, SetConstraint},
    config::{AllocationPolicy, EquipmentPolicy, ScenarioPolicy},
    error::EngineError,
    model::{Artifact, ArtifactId, ArtifactSubstat},
    optimizer::{
        ArtifactOptimizer, CancellationToken, DemandOutcome, OptimizationObjective,
        OptimizationRequest, OptimizerConfig, SolveControl,
    },
    scoring::{FULL_SUBSTAT_ROLLS, MAIN_STAT_SCORE_SHARE, SUBSTAT_SCORE_SHARE, ScoringEngine},
};

/// Substat selection weights used when an artifact has no captured pending
/// fourth substat (external snapshots): flat HP/ATK/DEF, percentage HP/ATK/DEF,
/// elemental mastery and energy recharge share `4` while crit rate and crit
/// damage share `3` (total weight `44`).
pub const UNKNOWN_FOURTH_WEIGHTS: [(StatKey, u8); 10] = [
    (StatKey::Hp, 6),
    (StatKey::Atk, 6),
    (StatKey::Def, 6),
    (StatKey::HpPercent, 4),
    (StatKey::AtkPercent, 4),
    (StatKey::DefPercent, 4),
    (StatKey::ElementalMastery, 4),
    (StatKey::EnergyRecharge, 4),
    (StatKey::CritRate, 3),
    (StatKey::CritDamage, 3),
];

/// Default starter threshold (slot normalized score) for characters without a
/// complete max-level baseline.
pub const DEFAULT_STARTER_THRESHOLD: f64 = 60.0;

const VALUE_SCALE: f64 = 10_000.0;
const WEIGHT_SCALE: f64 = 100_000.0;
const EPSILON: f64 = 1e-9;
const MAX_WEIGHTED_KEYS: usize = 520_000;

/// Returns the game substat selection weight for one substat key.
pub fn substat_selection_weight(stat: StatKey) -> u8 {
    UNKNOWN_FOURTH_WEIGHTS
        .iter()
        .find(|(key, _)| *key == stat)
        .map_or(0, |(_, weight)| *weight)
}

/// Returns whether a stat can appear as an artifact substat.
pub fn is_substat(stat: StatKey) -> bool {
    UNKNOWN_FOURTH_WEIGHTS.iter().any(|(key, _)| *key == stat)
}

/// Returns the maximum enhancement level for one rarity.
pub fn max_level_for_rarity(rarity: u8) -> Result<u8, EngineError> {
    if !(1..=5).contains(&rarity) {
        return Err(EngineError::InvalidArtifact(format!(
            "rarity must be in 1..=5, got {rarity}"
        )));
    }
    Ok(rarity.min(5).saturating_mul(4))
}

/// Returns the next enhancement checkpoint (`+4`, `+8`, ...) for an artifact.
pub fn next_checkpoint(artifact: &Artifact) -> Result<u8, EngineError> {
    let max_level = max_level_for_rarity(artifact.rarity)?;
    let used_checkpoints = artifact.level / 4;
    let max_checkpoints = max_level / 4;
    if used_checkpoints >= max_checkpoints {
        return Ok(max_level);
    }
    Ok((used_checkpoints + 1).saturating_mul(4))
}

/// One exact +20 substat outcome and its probability mass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhanceOutcome {
    /// Final active substats at the artifact's max level, sorted by key.
    pub substats: Vec<ArtifactSubstat>,
    /// Exact discrete probability mass of this outcome.
    pub probability: f64,
}

/// Complete discrete distribution of final +20 substats for one artifact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhanceDistribution {
    /// Artifact identity.
    pub artifact_id: ArtifactId,
    /// Artifact rarity.
    pub rarity: u8,
    /// Current artifact level.
    pub current_level: u8,
    /// Max level for the artifact rarity.
    pub max_level: u8,
    /// Next enhancement checkpoint.
    pub next_checkpoint: u8,
    /// Remaining enhancement checkpoints.
    pub remaining_checkpoints: u8,
    /// Whether the fourth substat was enumerated as an unknown branch.
    pub unknown_fourth: bool,
    /// Whether any active substat lacks captured `rolls`.
    pub missing_rolls: bool,
    /// Every distinct outcome sorted deterministically.
    pub outcomes: Vec<EnhanceOutcome>,
}

/// Conservative outcome envelope reported for predictions built from imported
/// snapshots without individual `rolls`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhanceBounds {
    /// Minimum final slot normalized score across outcomes.
    pub min_slot_score: f64,
    /// Maximum final slot normalized score across outcomes.
    pub max_slot_score: f64,
    /// Lower probability bound (`<= P(improvement)`).
    pub probability_lower: f64,
    /// Upper probability bound (`>= P(improvement)`).
    pub probability_upper: f64,
    /// Lower positive expected gain bound.
    pub expected_gain_lower: f64,
    /// Upper positive expected gain bound.
    pub expected_gain_upper: f64,
}

/// One target character's prediction for a candidate artifact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhancePrediction {
    /// Build target identity.
    pub target_id: String,
    /// Character key.
    pub character_key: CharacterKey,
    /// Purpose slug.
    pub purpose: String,
    /// Whether the character has a complete max-level baseline.
    pub baseline_available: bool,
    /// Whole-set baseline `F(I)` when available.
    pub baseline_score: Option<f64>,
    /// `P(new_set_score > F(I))` when a baseline is available.
    pub improvement_probability: Option<f64>,
    /// `E[max(0, new_set_score - F(I))]` when a baseline is available.
    pub expected_positive_gain: Option<f64>,
    /// Starter pass probability when no baseline is available.
    pub starter_probability: Option<f64>,
    /// Starter slot-score threshold.
    pub starter_threshold: f64,
    /// Candidate slot normalized score required to beat `F(I)` (best case).
    pub threshold_slot_score: f64,
    /// Maximum single-outcome positive gain.
    pub max_gain: f64,
    /// Next enhancement checkpoint for the candidate.
    pub next_checkpoint: u8,
    /// Number of discrete distribution buckets evaluated.
    pub distribution_states: usize,
    /// Conservative envelope for imported snapshots without `rolls`.
    pub bounds: Option<EnhanceBounds>,
}

/// Merged enhancement recommendation for one unaugmented artifact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhanceCandidate {
    /// Artifact identity.
    pub artifact_id: ArtifactId,
    /// Artifact set key.
    pub set_key: ArtifactSetKey,
    /// Artifact slot.
    pub slot: SlotKey,
    /// Artifact rarity.
    pub rarity: u8,
    /// Current artifact level.
    pub level: u8,
    /// Main stat key.
    pub main_stat: StatKey,
    /// Max level for the artifact rarity.
    pub max_level: u8,
    /// Next enhancement checkpoint.
    pub next_checkpoint: u8,
    /// Whether active substat roll data is complete.
    pub exact_rolls: bool,
    /// Whether any active substat lacks individual `rolls`.
    pub missing_rolls: bool,
    /// Applicable character predictions sorted best-first.
    pub predictions: Vec<EnhancePrediction>,
    /// Highest-ranked primary character target.
    pub primary_target_id: String,
    /// Primary target expected positive gain (`0.0` for starter-only).
    pub primary_expected_gain: f64,
    /// Primary target probability (`P(improvement)` or starter probability).
    pub primary_probability: f64,
    /// Whether the primary prediction is a starter prediction.
    pub primary_starter: bool,
}

/// One enabled target's baseline summary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhanceTargetSummary {
    /// Build target identity.
    pub target_id: String,
    /// Character key.
    pub character_key: CharacterKey,
    /// Purpose slug.
    pub purpose: String,
    /// Priority value.
    pub priority: u32,
    /// Whether a complete max-level baseline was solved.
    pub baseline_available: bool,
    /// Whole-set normalized baseline score when solved.
    pub baseline_score: Option<f64>,
}

/// Complete enhancement analysis for one inventory snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhanceAnalysis {
    /// Whether a cancellation token stopped the analysis.
    pub cancelled: bool,
    /// Enabled target summaries in priority order.
    pub targets: Vec<EnhanceTargetSummary>,
    /// Recommendation candidates sorted by primary expected gain then id.
    pub candidates: Vec<EnhanceCandidate>,
    /// Number of recommended candidates removed by `excluded_ids`.
    pub excluded_count: usize,
    /// Total candidates evaluated before exclusion.
    pub total_candidates: usize,
}

/// Sort key for enhancement recommendation queries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnhanceSort {
    /// Descending primary positive expected gain.
    #[default]
    ExpectedGain,
    /// Descending improvement probability.
    Probability,
}

/// Paginated projection query over one analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct EnhanceQuery {
    /// Optional target identity filter.
    pub target_id: Option<String>,
    /// Sort order.
    pub sort: EnhanceSort,
    /// Artifacts removed from the current round.
    pub excluded_ids: BTreeSet<ArtifactId>,
    /// Zero-based page index.
    pub page: usize,
    /// Page size (normally thirty).
    pub page_size: usize,
}

/// One paginated page of enhancement recommendations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhancePage {
    /// Rows for the current page.
    pub candidates: Vec<EnhanceCandidate>,
    /// Total candidates matching the filter after exclusion.
    pub total: usize,
    /// Current clamped page index.
    pub page: usize,
    /// Total page count (at least one).
    pub page_count: usize,
    /// Page size used.
    pub page_size: usize,
    /// Number of recommended candidates removed by `excluded_ids`.
    pub excluded_count: usize,
}

/// Prediction engine configuration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EnhanceConfig {
    /// Equipment and allocation policy used for the max-level baseline.
    pub policy: ScenarioPolicy,
    /// Objective maximized when solving the max-level baseline.
    pub objective: OptimizationObjective,
    /// Optimizer cropping configuration.
    pub optimizer: OptimizerConfig,
    /// Starter slot-score threshold used when no baseline exists.
    pub starter_threshold: f64,
}

impl Default for EnhanceConfig {
    fn default() -> Self {
        Self {
            policy: ScenarioPolicy {
                equipment: EquipmentPolicy::Borrow,
                allocation: AllocationPolicy::Independent,
            },
            objective: OptimizationObjective::NormalizedScore,
            optimizer: OptimizerConfig::default(),
            starter_threshold: DEFAULT_STARTER_THRESHOLD,
        }
    }
}

impl EnhanceConfig {
    /// Validates configurable bounds.
    pub fn validate(&self) -> Result<(), EngineError> {
        self.policy.validate()?;
        if !self.starter_threshold.is_finite() || !(0.0..=100.0).contains(&self.starter_threshold) {
            return Err(EngineError::InvalidConfig(
                "starter_threshold must be finite and in 0..=100".into(),
            ));
        }
        if self.optimizer.max_candidates_per_slot == 0 {
            return Err(EngineError::InvalidOptimization(
                "max_candidates_per_slot must be positive".into(),
            ));
        }
        if self.optimizer.progress_interval_nodes == 0 {
            return Err(EngineError::InvalidOptimization(
                "progress_interval_nodes must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Discrete-convolution sequential enhancement prediction engine.
#[derive(Clone, Debug)]
pub struct EnhanceEngine {
    scoring: ScoringEngine,
    optimizer: ArtifactOptimizer,
    config: EnhanceConfig,
}

impl EnhanceEngine {
    /// Builds an engine from one scoring table and config.
    pub fn new(scoring: ScoringEngine, config: EnhanceConfig) -> Result<Self, EngineError> {
        config.validate()?;
        let optimizer = ArtifactOptimizer::new(scoring.clone(), config.optimizer);
        Ok(Self {
            scoring,
            optimizer,
            config,
        })
    }

    /// Builds an engine with the checked-in baseline scoring tables.
    pub fn baseline() -> Result<Self, EngineError> {
        Self::new(ScoringEngine::baseline()?, EnhanceConfig::default())
    }

    /// Returns the scoring engine used by predictions.
    pub fn scoring(&self) -> &ScoringEngine {
        &self.scoring
    }

    /// Returns the engine configuration.
    pub fn config(&self) -> &EnhanceConfig {
        &self.config
    }

    /// Returns the exact discrete +20 substat distribution for one artifact.
    pub fn distribution(&self, artifact: &Artifact) -> Result<EnhanceDistribution, EngineError> {
        substat_distribution(artifact, &self.scoring)
    }

    /// Analyzes unmaxed artifacts against enabled targets without cancellation.
    pub fn analyze(
        &self,
        inventory: &[Artifact],
        targets: &[BuildTarget],
        excluded_ids: &BTreeSet<ArtifactId>,
    ) -> Result<EnhanceAnalysis, EngineError> {
        self.analyze_with_cancel(inventory, targets, excluded_ids, None)
    }

    /// Analyzes unmaxed artifacts against enabled targets with cancellation.
    pub fn analyze_with_cancel(
        &self,
        inventory: &[Artifact],
        targets: &[BuildTarget],
        excluded_ids: &BTreeSet<ArtifactId>,
        cancel: Option<&dyn CancellationToken>,
    ) -> Result<EnhanceAnalysis, EngineError> {
        self.config.validate()?;
        for artifact in inventory {
            artifact.validate()?;
        }
        let enabled: Vec<&BuildTarget> = targets.iter().filter(|target| target.enabled).collect();
        if cancel.is_some_and(CancellationToken::is_cancelled) {
            return Ok(EnhanceAnalysis {
                cancelled: true,
                targets: Vec::new(),
                candidates: Vec::new(),
                excluded_count: 0,
                total_candidates: 0,
            });
        }

        let maxed: Vec<Artifact> = inventory
            .iter()
            .filter(|artifact| is_maxed(artifact))
            .cloned()
            .collect();
        let mut runtimes = Vec::with_capacity(enabled.len());
        for target in &enabled {
            target.validate()?;
            if cancel.is_some_and(CancellationToken::is_cancelled) {
                return Ok(EnhanceAnalysis {
                    cancelled: true,
                    targets: Vec::new(),
                    candidates: Vec::new(),
                    excluded_count: 0,
                    total_candidates: 0,
                });
            }
            runtimes.push(self.build_target_runtime(target, &maxed, cancel)?);
        }
        let mut workspace = Workspace::new(&self.scoring, &self.config, &runtimes);
        let mut candidates = Vec::new();
        for artifact in inventory {
            if cancel.is_some_and(CancellationToken::is_cancelled) {
                return Ok(EnhanceAnalysis {
                    cancelled: true,
                    targets: Vec::new(),
                    candidates: Vec::new(),
                    excluded_count: 0,
                    total_candidates: 0,
                });
            }
            if is_maxed(artifact) {
                continue;
            }
            if artifact.substats.len() < 3 || artifact.substats.len() > 4 {
                continue;
            }
            let Some(candidate) = workspace.evaluate_candidate(artifact)? else {
                continue;
            };
            candidates.push(candidate);
        }

        sort_candidates_default(&mut candidates);
        let total_candidates = candidates.len();
        let (candidates, excluded_count) = filter_excluded(candidates, excluded_ids);
        let summaries = runtimes
            .iter()
            .map(|runtime| runtime.summary.clone())
            .collect();
        Ok(EnhanceAnalysis {
            cancelled: false,
            targets: summaries,
            candidates,
            excluded_count,
            total_candidates,
        })
    }

    fn build_target_runtime(
        &self,
        target: &BuildTarget,
        maxed: &[Artifact],
        cancel: Option<&dyn CancellationToken>,
    ) -> Result<TargetRuntime, EngineError> {
        let request = OptimizationRequest {
            demands: vec![target.clone()],
            scenarios: Vec::new(),
            policy: self.config.policy,
            objective: self.config.objective,
            reserved_ids: BTreeSet::new(),
        };
        let control = match cancel {
            Some(token) => SolveControl::new().with_cancel(token),
            None => SolveControl::new(),
        };
        let result = self
            .optimizer
            .solve_with_control(maxed, &request, &control)?;
        let (baseline_available, baseline_score) = result
            .demands
            .first()
            .and_then(|demand| match &demand.outcome {
                DemandOutcome::Solved { build } => Some((true, build.normalized_score)),
                DemandOutcome::Infeasible { .. } | DemandOutcome::Cancelled => None,
            })
            .unwrap_or((false, 0.0));
        let mut maxed_infos = Vec::new();
        for artifact in maxed {
            let borrowable = match self.config.policy.equipment {
                EquipmentPolicy::Borrow => true,
                EquipmentPolicy::Protected => {
                    artifact.location.is_none()
                        || artifact.location.as_ref() == Some(&target.character_key)
                }
            };
            if !borrowable {
                continue;
            }
            if target.main_stat_weight(artifact.slot, artifact.main_stat) == 0 {
                continue;
            }
            let max_level = max_level_for_rarity(artifact.rarity)?;
            let level = artifact.level.min(max_level);
            let metrics = artifact_metrics(&self.scoring, target, artifact, level, None)?;
            let score = slot_normalized_score(
                metrics.main_match,
                metrics.effect.noncrit + metrics.effect.crit,
            );
            maxed_infos.push(MaxedInfo {
                slot_idx: slot_index(artifact.slot),
                set_key: artifact.set_key.clone(),
                option: SlotOption {
                    main_match: metrics.main_match,
                    noncrit: metrics.effect.noncrit,
                    crit: metrics.effect.crit,
                    crit_rate_total: metrics.effect.crit_rate,
                    er_total: metrics.effect.er,
                    score,
                },
            });
        }
        Ok(TargetRuntime {
            summary: EnhanceTargetSummary {
                target_id: target.target_id.clone(),
                character_key: target.character_key.clone(),
                purpose: target.purpose.clone(),
                priority: target.priority,
                baseline_available,
                baseline_score: baseline_available.then_some(baseline_score),
            },
            target: target.clone(),
            baseline_available,
            baseline_score,
            maxed_infos,
        })
    }
}

impl EnhanceAnalysis {
    /// Applies `excluded_ids`, optional target filter, sort order, and paging.
    pub fn query(&self, query: &EnhanceQuery) -> EnhancePage {
        let excluded_count = self
            .candidates
            .iter()
            .filter(|candidate| query.excluded_ids.contains(&candidate.artifact_id))
            .count();
        let mut matched: Vec<EnhanceCandidate> = self
            .candidates
            .iter()
            .filter(|candidate| !query.excluded_ids.contains(&candidate.artifact_id))
            .filter(|candidate| {
                query.target_id.as_ref().is_none_or(|wanted| {
                    candidate
                        .predictions
                        .iter()
                        .any(|prediction| &prediction.target_id == wanted)
                })
            })
            .cloned()
            .collect();
        let target_id = query.target_id.as_deref();
        matched.sort_by(|left, right| compare_candidates(left, right, target_id, query.sort));
        let total = matched.len();
        let page_size = query.page_size.max(1);
        let page_count = total.div_ceil(page_size).max(1);
        let page = query.page.min(page_count - 1);
        let start = page.saturating_mul(page_size);
        let end = (start + page_size).min(total);
        let candidates = matched.get(start..end).unwrap_or(&[]).to_vec();
        EnhancePage {
            candidates,
            total,
            page,
            page_count,
            page_size,
            excluded_count,
        }
    }
}

fn prediction_field(
    candidate: &EnhanceCandidate,
    target_id: Option<&str>,
    field: PredictionField,
) -> f64 {
    let prediction = if let Some(wanted) = target_id {
        candidate
            .predictions
            .iter()
            .find(|prediction| prediction.target_id == wanted)
    } else {
        candidate.predictions.first()
    };
    prediction.map_or(0.0, |item| match field {
        PredictionField::ExpectedGain => item.expected_positive_gain.unwrap_or(0.0),
        PredictionField::Probability => item
            .improvement_probability
            .unwrap_or_else(|| item.starter_probability.unwrap_or(0.0)),
        PredictionField::Starter => item.starter_probability.unwrap_or(0.0),
    })
}

enum PredictionField {
    ExpectedGain,
    Probability,
    Starter,
}

fn compare_candidates(
    left: &EnhanceCandidate,
    right: &EnhanceCandidate,
    target_id: Option<&str>,
    sort: EnhanceSort,
) -> std::cmp::Ordering {
    let left_gain = prediction_field(left, target_id, PredictionField::ExpectedGain);
    let right_gain = prediction_field(right, target_id, PredictionField::ExpectedGain);
    let left_probability = prediction_field(left, target_id, PredictionField::Probability);
    let right_probability = prediction_field(right, target_id, PredictionField::Probability);
    let left_starter = prediction_field(left, target_id, PredictionField::Starter);
    let right_starter = prediction_field(right, target_id, PredictionField::Starter);
    let order = match sort {
        EnhanceSort::ExpectedGain => right_gain
            .total_cmp(&left_gain)
            .then_with(|| right_probability.total_cmp(&left_probability))
            .then_with(|| right_starter.total_cmp(&left_starter)),
        EnhanceSort::Probability => right_probability
            .total_cmp(&left_probability)
            .then_with(|| right_gain.total_cmp(&left_gain))
            .then_with(|| right_starter.total_cmp(&left_starter)),
    };
    order.then_with(|| left.artifact_id.cmp(&right.artifact_id))
}

fn sort_candidates_default(candidates: &mut [EnhanceCandidate]) {
    candidates
        .sort_by(|left, right| compare_candidates(left, right, None, EnhanceSort::ExpectedGain));
}

fn filter_excluded(
    candidates: Vec<EnhanceCandidate>,
    excluded_ids: &BTreeSet<ArtifactId>,
) -> (Vec<EnhanceCandidate>, usize) {
    if excluded_ids.is_empty() {
        return (candidates, 0);
    }
    let before = candidates.len();
    let kept: Vec<EnhanceCandidate> = candidates
        .into_iter()
        .filter(|candidate| !excluded_ids.contains(&candidate.artifact_id))
        .collect();
    let excluded = before.saturating_sub(kept.len());
    (kept, excluded)
}

fn is_maxed(artifact: &Artifact) -> bool {
    max_level_for_rarity(artifact.rarity).is_ok_and(|max_level| artifact.level >= max_level)
}

fn slot_index(slot: SlotKey) -> usize {
    SlotKey::ALL
        .iter()
        .position(|candidate| *candidate == slot)
        .unwrap_or(0)
}

fn rarity_from_u8(rarity: u8) -> Result<Rarity, EngineError> {
    Ok(Rarity::from_value(rarity)?)
}

fn scale_value(value: f64) -> i64 {
    (value * VALUE_SCALE).round() as i64
}

fn scale_weight(value: f64) -> i64 {
    (value * WEIGHT_SCALE).round() as i64
}

fn unscale_weight(key: i64) -> f64 {
    key as f64 / WEIGHT_SCALE
}

fn unscale_value(key: i64) -> f64 {
    key as f64 / VALUE_SCALE
}

fn current_substat_value(substat: &ArtifactSubstat) -> f64 {
    if substat.rolls.is_empty() {
        substat.value
    } else {
        substat.rolls.iter().sum()
    }
}

fn substat_tiers(
    scoring: &ScoringEngine,
    rarity: Rarity,
    stat: StatKey,
) -> Result<Vec<f64>, EngineError> {
    Ok(scoring.substat_reference(rarity, stat)?.tiers.clone())
}

fn five_star_tier_max(scoring: &ScoringEngine, stat: StatKey) -> Result<f64, EngineError> {
    let max = scoring.substat_reference(Rarity::Five, stat)?.max;
    if max <= 0.0 {
        return Err(EngineError::MissingTier {
            table: "artifactSubStats",
            key: format!("5:{stat}"),
        });
    }
    Ok(max)
}

/// Returns whether one value matches a display tier within display tolerance.
fn matching_tier(tiers: &[f64], value: f64) -> bool {
    tiers.iter().any(|tier| (tier - value).abs() <= 1e-4)
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ActivationKey {
    None,
    Uniform { key: StatKey },
    Exact { key: StatKey, value_key: i64 },
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PatternKey {
    rarity: u8,
    active_keys: Vec<StatKey>,
    main_stat: StatKey,
    normal_rolls: u8,
    activation: ActivationKey,
}

struct PlannedEnhancement {
    pattern: PatternKey,
    remaining: u8,
    max_level: u8,
    next_checkpoint: u8,
    unknown_fourth: bool,
    missing_rolls: bool,
    exact_rolls: bool,
}

fn plan_enhancement(
    artifact: &Artifact,
    scoring: &ScoringEngine,
) -> Result<PlannedEnhancement, EngineError> {
    let rarity = rarity_from_u8(artifact.rarity)?;
    let max_level = max_level_for_rarity(artifact.rarity)?;
    let max_upgrades = artifact.rarity.min(5);
    let used = (artifact.level / 4).min(max_upgrades);
    let remaining = max_upgrades.saturating_sub(used);
    let mut active_keys: Vec<StatKey> = artifact
        .substats
        .iter()
        .map(|substat| substat.key)
        .collect();
    active_keys.sort_unstable();
    let missing_rolls = artifact.substats.iter().any(|substat| !substat.has_rolls());
    let state = artifact.upgrade_state();
    let exact_rolls = state.exact_rolls;
    let next_checkpoint = if used < max_upgrades {
        (used + 1).saturating_mul(4)
    } else {
        max_level
    };
    if artifact.substats.len() == 4 {
        return Ok(PlannedEnhancement {
            pattern: PatternKey {
                rarity: artifact.rarity,
                active_keys,
                main_stat: StatKey::Hp,
                normal_rolls: remaining,
                activation: ActivationKey::None,
            },
            remaining,
            max_level,
            next_checkpoint,
            unknown_fourth: false,
            missing_rolls,
            exact_rolls,
        });
    }
    if artifact.substats.len() != 3 {
        return Err(EngineError::InvalidArtifact(
            "enhancement prediction requires three or four active substats".into(),
        ));
    }
    if remaining == 0 {
        return Ok(PlannedEnhancement {
            pattern: PatternKey {
                rarity: artifact.rarity,
                active_keys,
                main_stat: StatKey::Hp,
                normal_rolls: 0,
                activation: ActivationKey::None,
            },
            remaining,
            max_level,
            next_checkpoint,
            unknown_fourth: false,
            missing_rolls,
            exact_rolls,
        });
    }
    let normal_rolls = remaining.saturating_sub(1);
    let pending = artifact.unactivated_substats.iter().find(|candidate| {
        is_substat(candidate.key)
            && candidate.key != artifact.main_stat
            && !active_keys.contains(&candidate.key)
    });
    let activation = if let Some(pending) = pending {
        let tiers = substat_tiers(scoring, rarity, pending.key)?;
        if let Some(initial) = pending
            .initial_value
            .or_else(|| pending.rolls.first().copied())
            .filter(|value| value.is_finite() && *value >= 0.0)
        {
            ActivationKey::Exact {
                key: pending.key,
                value_key: scale_value(initial),
            }
        } else if pending.value.is_finite()
            && pending.value > 0.0
            && matching_tier(&tiers, pending.value)
        {
            ActivationKey::Exact {
                key: pending.key,
                value_key: scale_value(pending.value),
            }
        } else {
            ActivationKey::Uniform { key: pending.key }
        }
    } else {
        ActivationKey::Unknown
    };
    let unknown_fourth = matches!(activation, ActivationKey::Unknown);
    let pattern_main = if unknown_fourth {
        artifact.main_stat
    } else {
        StatKey::Hp
    };
    Ok(PlannedEnhancement {
        pattern: PatternKey {
            rarity: artifact.rarity,
            active_keys,
            main_stat: pattern_main,
            normal_rolls,
            activation,
        },
        remaining,
        max_level,
        next_checkpoint,
        unknown_fourth,
        missing_rolls,
        exact_rolls,
    })
}

type ActivationBranch = (StatKey, f64, Vec<(f64, f64)>);

fn activation_branches(
    scoring: &ScoringEngine,
    pattern: &PatternKey,
) -> Result<Vec<ActivationBranch>, EngineError> {
    let rarity = rarity_from_u8(pattern.rarity)?;
    match &pattern.activation {
        ActivationKey::None => Ok(Vec::new()),
        ActivationKey::Uniform { key } => {
            let tiers = substat_tiers(scoring, rarity, *key)?;
            let probability = if tiers.is_empty() {
                0.0
            } else {
                1.0 / tiers.len() as f64
            };
            Ok(vec![(
                *key,
                1.0,
                tiers
                    .into_iter()
                    .map(|value| (value, probability))
                    .collect(),
            )])
        }
        ActivationKey::Exact { key, value_key } => {
            Ok(vec![(*key, 1.0, vec![(unscale_value(*value_key), 1.0)])])
        }
        ActivationKey::Unknown => {
            let allowed: Vec<(StatKey, u8)> = UNKNOWN_FOURTH_WEIGHTS
                .iter()
                .copied()
                .filter(|(key, _)| *key != pattern.main_stat && !pattern.active_keys.contains(key))
                .collect();
            let total: u32 = allowed.iter().map(|(_, weight)| u32::from(*weight)).sum();
            if total == 0 {
                return Ok(Vec::new());
            }
            let mut branches = Vec::with_capacity(allowed.len());
            for (key, weight) in allowed {
                let tiers = substat_tiers(scoring, rarity, key)?;
                let value_probability = if tiers.is_empty() {
                    0.0
                } else {
                    1.0 / tiers.len() as f64
                };
                branches.push((
                    key,
                    f64::from(weight) / f64::from(total),
                    tiers
                        .into_iter()
                        .map(|value| (value, value_probability))
                        .collect(),
                ));
            }
            Ok(branches)
        }
    }
}

#[derive(Clone, Copy)]
struct ActivationValue {
    key: StatKey,
    value: f64,
    probability: f64,
}

fn activation_values(
    scoring: &ScoringEngine,
    pattern: &PatternKey,
) -> Result<Vec<ActivationValue>, EngineError> {
    let mut values = Vec::new();
    for (key, key_probability, tier_values) in activation_branches(scoring, pattern)? {
        for (value, value_probability) in tier_values {
            values.push(ActivationValue {
                key,
                value,
                probability: key_probability * value_probability,
            });
        }
    }
    Ok(values)
}

/// Exact discrete +20 substat distribution for one artifact.
pub fn substat_distribution(
    artifact: &Artifact,
    scoring: &ScoringEngine,
) -> Result<EnhanceDistribution, EngineError> {
    artifact.validate()?;
    let planned = plan_enhancement(artifact, scoring)?;
    let rarity = rarity_from_u8(artifact.rarity)?;
    let base: BTreeMap<StatKey, i64> = artifact
        .substats
        .iter()
        .map(|substat| (substat.key, scale_value(current_substat_value(substat))))
        .collect();
    let pattern = &planned.pattern;
    if pattern.active_keys.len() == 4 {
        let keys: [StatKey; 4] = [
            pattern.active_keys[0],
            pattern.active_keys[1],
            pattern.active_keys[2],
            pattern.active_keys[3],
        ];
        let mut tiers: [Vec<i64>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        for (index, key) in keys.iter().enumerate() {
            let values = substat_tiers(scoring, rarity, *key)?;
            tiers[index] = values.into_iter().map(scale_value).collect();
        }
        let normal = normal_vector_distribution(&tiers, pattern.normal_rolls);
        let mut outcomes = Vec::with_capacity(normal.len());
        for (increments, probability) in normal {
            if probability <= 0.0 {
                continue;
            }
            let mut substats = Vec::with_capacity(4);
            for (index, key) in keys.iter().enumerate() {
                let current = base.get(key).copied().unwrap_or(0);
                substats.push(ArtifactSubstat {
                    key: *key,
                    value: unscale_value(current + increments[index]),
                    initial_value: None,
                    rolls: Vec::new(),
                });
            }
            outcomes.push(EnhanceOutcome {
                substats,
                probability,
            });
        }
        outcomes.sort_by(compare_outcomes);
        return Ok(EnhanceDistribution {
            artifact_id: artifact.id.clone(),
            rarity: artifact.rarity,
            current_level: artifact.level,
            max_level: planned.max_level,
            next_checkpoint: planned.next_checkpoint,
            remaining_checkpoints: planned.remaining,
            unknown_fourth: planned.unknown_fourth,
            missing_rolls: planned.missing_rolls,
            outcomes,
        });
    }
    if pattern.active_keys.len() != 3 || pattern.normal_rolls == 0 && planned.remaining == 0 {
        return Ok(EnhanceDistribution {
            artifact_id: artifact.id.clone(),
            rarity: artifact.rarity,
            current_level: artifact.level,
            max_level: planned.max_level,
            next_checkpoint: planned.next_checkpoint,
            remaining_checkpoints: planned.remaining,
            unknown_fourth: false,
            missing_rolls: planned.missing_rolls,
            outcomes: vec![EnhanceOutcome {
                substats: sorted_artifact_substats(&base),
                probability: 1.0,
            }],
        });
    }
    let branches = activation_values(scoring, pattern)?;
    let mut merged: BTreeMap<Vec<(StatKey, i64)>, f64> = BTreeMap::new();
    for branch in &branches {
        if branch.probability <= 0.0 {
            continue;
        }
        let mut keys = pattern.active_keys.clone();
        keys.push(branch.key);
        keys.sort_unstable();
        let key_array: [StatKey; 4] = [keys[0], keys[1], keys[2], keys[3]];
        let mut tiers: [Vec<i64>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        for (index, key) in key_array.iter().enumerate() {
            let values = substat_tiers(scoring, rarity, *key)?;
            tiers[index] = values.into_iter().map(scale_value).collect();
        }
        let normal = normal_vector_distribution(&tiers, pattern.normal_rolls);
        let new_index = key_array
            .iter()
            .position(|key| *key == branch.key)
            .unwrap_or(0);
        let activation_increment = scale_value(branch.value);
        for (increments, state_probability) in &normal {
            let mut state = *increments;
            state[new_index] += activation_increment;
            let mut final_stats = Vec::with_capacity(4);
            for (index, key) in key_array.iter().enumerate() {
                let current = base.get(key).copied().unwrap_or(0);
                final_stats.push((*key, current + state[index]));
            }
            *merged.entry(final_stats).or_insert(0.0) += branch.probability * state_probability;
        }
    }
    let mut outcomes = Vec::with_capacity(merged.len());
    for (stats, probability) in merged {
        if probability <= 0.0 {
            continue;
        }
        let substats = stats
            .into_iter()
            .map(|(key, value)| ArtifactSubstat {
                key,
                value: unscale_value(value),
                initial_value: None,
                rolls: Vec::new(),
            })
            .collect();
        outcomes.push(EnhanceOutcome {
            substats,
            probability,
        });
    }
    outcomes.sort_by(compare_outcomes);
    // Normalize tiny floating drift so the reported distribution sums to one.
    let total: f64 = outcomes.iter().map(|outcome| outcome.probability).sum();
    if total > 0.0 && (total - 1.0).abs() > 1e-12 {
        for outcome in &mut outcomes {
            outcome.probability /= total;
        }
    }
    Ok(EnhanceDistribution {
        artifact_id: artifact.id.clone(),
        rarity: artifact.rarity,
        current_level: artifact.level,
        max_level: planned.max_level,
        next_checkpoint: planned.next_checkpoint,
        remaining_checkpoints: planned.remaining,
        unknown_fourth: planned.unknown_fourth,
        missing_rolls: planned.missing_rolls,
        outcomes,
    })
}

fn compare_outcomes(left: &EnhanceOutcome, right: &EnhanceOutcome) -> std::cmp::Ordering {
    let left_key = left
        .substats
        .iter()
        .map(|substat| (substat.key, scale_value(substat.value)));
    let right_key = right
        .substats
        .iter()
        .map(|substat| (substat.key, scale_value(substat.value)));
    left_key
        .cmp(right_key)
        .then_with(|| left.probability.total_cmp(&right.probability))
}

fn sorted_artifact_substats(base: &BTreeMap<StatKey, i64>) -> Vec<ArtifactSubstat> {
    base.iter()
        .map(|(key, value)| ArtifactSubstat {
            key: *key,
            value: unscale_value(*value),
            initial_value: None,
            rolls: Vec::new(),
        })
        .collect()
}

fn normal_vector_distribution(tiers: &[Vec<i64>; 4], rolls: u8) -> BTreeMap<[i64; 4], f64> {
    let mut distribution: BTreeMap<[i64; 4], f64> = BTreeMap::new();
    distribution.insert([0; 4], 1.0);
    if rolls == 0 {
        return distribution;
    }
    let mut outcomes: Vec<(usize, i64, f64)> = Vec::new();
    for (line, values) in tiers.iter().enumerate() {
        if values.is_empty() {
            continue;
        }
        let probability = 0.25 / values.len() as f64;
        for &value in values {
            outcomes.push((line, value, probability));
        }
    }
    for _ in 0..rolls {
        let mut next: BTreeMap<[i64; 4], f64> = BTreeMap::new();
        for (state, state_probability) in &distribution {
            for &(line, value, probability) in &outcomes {
                let mut updated = *state;
                updated[line] += value;
                *next.entry(updated).or_insert(0.0) += *state_probability * probability;
            }
        }
        distribution = next;
    }
    distribution
}

// ---------------------------------------------------------------------------
// Target baseline, slot frontiers, and prediction evaluation
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct RollEffect {
    noncrit: f64,
    crit: f64,
    crit_rate: f64,
    er: f64,
}

impl RollEffect {
    fn zero() -> Self {
        Self {
            noncrit: 0.0,
            crit: 0.0,
            crit_rate: 0.0,
            er: 0.0,
        }
    }

    fn add(&mut self, other: &Self) {
        self.noncrit += other.noncrit;
        self.crit += other.crit;
        self.crit_rate += other.crit_rate;
        self.er += other.er;
    }
}

#[derive(Clone, Debug)]
struct ArtifactMetrics {
    main_match: f64,
    effect: RollEffect,
}

fn substat_effect(
    scoring: &ScoringEngine,
    target: &BuildTarget,
    stat: StatKey,
    value: f64,
) -> Result<RollEffect, EngineError> {
    let tier_max = five_star_tier_max(scoring, stat)?;
    let effective = value / tier_max;
    let weighted = effective * f64::from(target.substat_weight(stat)) / 100.0;
    let mut effect = RollEffect::zero();
    if stat == StatKey::CritRate {
        effect.crit = weighted;
        effect.crit_rate = value;
    } else {
        effect.noncrit = weighted;
    }
    if stat == StatKey::EnergyRecharge {
        effect.er = value;
    }
    Ok(effect)
}

fn artifact_metrics(
    scoring: &ScoringEngine,
    target: &BuildTarget,
    artifact: &Artifact,
    level: u8,
    final_substats: Option<&[(StatKey, f64)]>,
) -> Result<ArtifactMetrics, EngineError> {
    let rarity = rarity_from_u8(artifact.rarity)?;
    let main_value = scoring.main_stat_value(artifact.slot, rarity, level, artifact.main_stat)?;
    let max_main_weight = target.max_main_stat_weight(artifact.slot);
    let main_match = if max_main_weight == 0 {
        0.0
    } else {
        f64::from(target.main_stat_weight(artifact.slot, artifact.main_stat))
            / f64::from(max_main_weight)
    };
    let mut effect = RollEffect::zero();
    if artifact.main_stat == StatKey::CritRate {
        effect.crit_rate += main_value;
    }
    if artifact.main_stat == StatKey::EnergyRecharge {
        effect.er += main_value;
    }
    if let Some(stats) = final_substats {
        for &(stat, value) in stats {
            if stat == artifact.main_stat {
                continue;
            }
            let contribution = substat_effect(scoring, target, stat, value)?;
            effect.add(&contribution);
        }
    } else {
        for substat in &artifact.substats {
            let contribution =
                substat_effect(scoring, target, substat.key, current_substat_value(substat))?;
            effect.add(&contribution);
        }
    }
    Ok(ArtifactMetrics { main_match, effect })
}

fn slot_normalized_score(main_match: f64, weighted_rolls: f64) -> f64 {
    let ratio = (weighted_rolls / FULL_SUBSTAT_ROLLS).clamp(0.0, 1.0);
    (MAIN_STAT_SCORE_SHARE * main_match + SUBSTAT_SCORE_SHARE * ratio) * 100.0
}

#[derive(Clone, Debug)]
struct MaxedInfo {
    slot_idx: usize,
    set_key: ArtifactSetKey,
    option: SlotOption,
}

#[derive(Clone, Copy, Debug, Default)]
struct SlotOption {
    main_match: f64,
    noncrit: f64,
    crit: f64,
    crit_rate_total: f64,
    er_total: f64,
    score: f64,
}

impl SlotOption {
    fn score_at(&self, scale: f64) -> f64 {
        slot_normalized_score(self.main_match, self.noncrit + self.crit * scale)
    }
}

#[derive(Clone, Copy, Debug)]
struct OtherState {
    slots: [SlotOption; 4],
    er_sum: f64,
    crit_sum: f64,
    score_sum: f64,
}

impl OtherState {
    fn score_sum_at(&self, scale: f64) -> f64 {
        self.slots.iter().map(|option| option.score_at(scale)).sum()
    }
}

#[derive(Clone, Debug, Default)]
struct ModeFrontier {
    states: Vec<OtherState>,
}

#[derive(Clone, Debug, Default)]
struct ForcedFrontier {
    all_states: Vec<OtherState>,
    max_score: f64,
    er_frontier: Vec<(f64, f64)>,
    er_suffix_max: Vec<f64>,
}

impl ForcedFrontier {
    fn from_states(states: Vec<OtherState>) -> Self {
        if states.is_empty() {
            return Self::default();
        }
        let max_score = states
            .iter()
            .map(|state| state.score_sum)
            .fold(f64::NEG_INFINITY, f64::max);
        let mut sorted: Vec<(f64, f64)> = states
            .iter()
            .map(|state| (state.er_sum, state.score_sum))
            .collect();
        sorted.sort_by(|left, right| left.0.total_cmp(&right.0));
        let mut er_frontier: Vec<(f64, f64)> = Vec::new();
        for (er, score) in sorted {
            if let Some(last) = er_frontier.last_mut()
                && (last.0 - er).abs() <= EPSILON
            {
                if score > last.1 {
                    last.1 = score;
                }
                continue;
            }
            er_frontier.push((er, score));
        }
        let count = er_frontier.len();
        let mut er_suffix_max = vec![f64::NEG_INFINITY; count];
        let mut best = f64::NEG_INFINITY;
        for index in (0..count).rev() {
            let score = er_frontier
                .get(index)
                .map_or(f64::NEG_INFINITY, |entry| entry.1);
            if score > best {
                best = score;
            }
            if let Some(cell) = er_suffix_max.get_mut(index) {
                *cell = best;
            }
        }
        Self {
            all_states: states,
            max_score,
            er_frontier,
            er_suffix_max,
        }
    }

    fn best_score_with_er(&self, required_er: f64) -> Option<f64> {
        if self.er_frontier.is_empty() {
            return None;
        }
        let index = self
            .er_frontier
            .partition_point(|(er, _)| *er + EPSILON < required_er);
        self.er_suffix_max
            .get(index)
            .copied()
            .filter(|score| score.is_finite())
    }

    fn best_score_ignoring_er(&self) -> Option<f64> {
        self.max_score.is_finite().then_some(self.max_score)
    }
}

#[derive(Clone, Debug)]
struct TargetRuntime {
    summary: EnhanceTargetSummary,
    target: BuildTarget,
    baseline_available: bool,
    baseline_score: f64,
    maxed_infos: Vec<MaxedInfo>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ScalarDelta(i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PairDelta {
    weighted: i64,
    er: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct EffectDelta {
    noncrit: i64,
    crit: i64,
    crit_rate: i64,
    er: i64,
}

trait DeltaKey: Copy + Ord {
    fn zero() -> Self;
    fn add(self, other: Self) -> Self;
}

impl DeltaKey for ScalarDelta {
    fn zero() -> Self {
        Self(0)
    }
    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl DeltaKey for PairDelta {
    fn zero() -> Self {
        Self { weighted: 0, er: 0 }
    }
    fn add(self, other: Self) -> Self {
        Self {
            weighted: self.weighted + other.weighted,
            er: self.er + other.er,
        }
    }
}

impl DeltaKey for EffectDelta {
    fn zero() -> Self {
        Self {
            noncrit: 0,
            crit: 0,
            crit_rate: 0,
            er: 0,
        }
    }
    fn add(self, other: Self) -> Self {
        Self {
            noncrit: self.noncrit + other.noncrit,
            crit: self.crit + other.crit,
            crit_rate: self.crit_rate + other.crit_rate,
            er: self.er + other.er,
        }
    }
}

#[derive(Clone, Debug)]
struct ScalarDistribution {
    keys: Vec<i64>,
    suffix_prob: Vec<f64>,
    suffix_key_sum: Vec<f64>,
    states: usize,
}

impl ScalarDistribution {
    fn from_entries(mut entries: Vec<(i64, f64)>) -> Self {
        entries.sort_by_key(|entry| entry.0);
        let mut merged: Vec<(i64, f64)> = Vec::with_capacity(entries.len());
        for (key, probability) in entries {
            if probability <= 0.0 {
                continue;
            }
            if let Some(last) = merged.last_mut()
                && last.0 == key
            {
                last.1 += probability;
                continue;
            }
            merged.push((key, probability));
        }
        let states = merged.len();
        let mut keys = Vec::with_capacity(states);
        let mut suffix_prob = vec![0.0; states + 1];
        let mut suffix_key_sum = vec![0.0; states + 1];
        for (key, _) in &merged {
            keys.push(*key);
        }
        for index in (0..states).rev() {
            let (key, probability) = merged.get(index).copied().unwrap_or((0, 0.0));
            suffix_prob[index] = suffix_prob[index + 1] + probability;
            suffix_key_sum[index] = suffix_key_sum[index + 1] + probability * key as f64;
        }
        Self {
            keys,
            suffix_prob,
            suffix_key_sum,
            states,
        }
    }

    fn tail_probability(&self, index: usize) -> f64 {
        self.suffix_prob.get(index).copied().unwrap_or(0.0)
    }

    fn tail_key_sum(&self, index: usize) -> f64 {
        self.suffix_key_sum.get(index).copied().unwrap_or(0.0)
    }
}

#[derive(Clone, Debug, Default)]
struct PairDistribution {
    groups: Vec<PairGroup>,
}

#[derive(Clone, Debug)]
struct PairGroup {
    er_key: i64,
    profile: ScalarDistribution,
}

impl PairDistribution {
    fn from_entries(entries: Vec<(PairDelta, f64)>) -> Self {
        let mut by_er: BTreeMap<i64, Vec<(i64, f64)>> = BTreeMap::new();
        for (delta, probability) in entries {
            if probability <= 0.0 {
                continue;
            }
            by_er
                .entry(delta.er)
                .or_default()
                .push((delta.weighted, probability));
        }
        let groups = by_er
            .into_iter()
            .map(|(er_key, values)| PairGroup {
                er_key,
                profile: ScalarDistribution::from_entries(values),
            })
            .collect();
        Self { groups }
    }
}

#[derive(Clone, Debug, Default)]
struct EffectDistribution {
    entries: Vec<(EffectDelta, f64)>,
}

struct ScalarConvolver {
    scratch: Vec<f64>,
    touched: Vec<usize>,
}

impl ScalarConvolver {
    fn new() -> Self {
        Self {
            scratch: vec![0.0; MAX_WEIGHTED_KEYS],
            touched: Vec::new(),
        }
    }

    fn convolve(&mut self, left: &[(i64, f64)], right: &[(i64, f64)]) -> Vec<(i64, f64)> {
        if left.is_empty() || right.is_empty() {
            return Vec::new();
        }
        for &(left_key, left_probability) in left {
            if left_key < 0 {
                continue;
            }
            for &(right_key, right_probability) in right {
                if right_key < 0 {
                    continue;
                }
                let sum = left_key.saturating_add(right_key);
                let Ok(index) = usize::try_from(sum) else {
                    continue;
                };
                if index >= self.scratch.len() {
                    continue;
                }
                if let Some(cell) = self.scratch.get_mut(index) {
                    if *cell == 0.0 {
                        self.touched.push(index);
                    }
                    *cell += left_probability * right_probability;
                }
            }
        }
        self.touched.sort_unstable();
        let mut output = Vec::with_capacity(self.touched.len());
        for index in self.touched.drain(..) {
            if let Some(cell) = self.scratch.get_mut(index) {
                let probability = *cell;
                *cell = 0.0;
                if probability > 0.0 {
                    output.push((i64::try_from(index).unwrap_or(0), probability));
                }
            }
        }
        output
    }
}

struct Workspace<'a> {
    scoring: &'a ScoringEngine,
    config: &'a EnhanceConfig,
    runtimes: &'a [TargetRuntime],
    normal_scalar_cache: BTreeMap<(usize, u8, [StatKey; 4], u8), Rc<Vec<(i64, f64)>>>,
    normal_pair_cache: BTreeMap<(usize, u8, [StatKey; 4], u8), Rc<Vec<(PairDelta, f64)>>>,
    normal_effect_cache: BTreeMap<(usize, u8, [StatKey; 4], u8), Rc<Vec<(EffectDelta, f64)>>>,
    scalar_cache: BTreeMap<(usize, PatternKey), Rc<ScalarDistribution>>,
    pair_cache: BTreeMap<(usize, PatternKey), Rc<PairDistribution>>,
    effect_cache: BTreeMap<(usize, PatternKey), Rc<EffectDistribution>>,
    slot_options_cache: BTreeMap<(usize, usize, Option<ArtifactSetKey>), Rc<Vec<SlotOption>>>,
    mode_frontier_cache: BTreeMap<(usize, usize, [Option<ArtifactSetKey>; 4]), Rc<ModeFrontier>>,
    forced_frontier_cache: BTreeMap<(usize, usize, ArtifactSetKey), Rc<ForcedFrontier>>,
    scalar_convolver: ScalarConvolver,
}

impl<'a> Workspace<'a> {
    fn new(
        scoring: &'a ScoringEngine,
        config: &'a EnhanceConfig,
        runtimes: &'a [TargetRuntime],
    ) -> Self {
        Self {
            scoring,
            config,
            runtimes,
            normal_scalar_cache: BTreeMap::new(),
            normal_pair_cache: BTreeMap::new(),
            normal_effect_cache: BTreeMap::new(),
            scalar_cache: BTreeMap::new(),
            pair_cache: BTreeMap::new(),
            effect_cache: BTreeMap::new(),
            slot_options_cache: BTreeMap::new(),
            mode_frontier_cache: BTreeMap::new(),
            forced_frontier_cache: BTreeMap::new(),
            scalar_convolver: ScalarConvolver::new(),
        }
    }

    fn evaluate_candidate(
        &mut self,
        artifact: &Artifact,
    ) -> Result<Option<EnhanceCandidate>, EngineError> {
        let planned = plan_enhancement(artifact, self.scoring)?;
        let mut predictions = Vec::new();
        for (target_idx, runtime) in self.runtimes.iter().enumerate() {
            let target = runtime.target.clone();
            if target.main_stat_weight(artifact.slot, artifact.main_stat) == 0 {
                continue;
            }
            let metrics =
                artifact_metrics(self.scoring, &target, artifact, planned.max_level, None)?;
            let prediction = self
                .predict_for_target(target_idx, &target, runtime, artifact, &planned, &metrics)?;
            if let Some(prediction) = prediction {
                predictions.push(prediction);
            }
        }
        if predictions.is_empty() {
            return Ok(None);
        }
        sort_predictions(&mut predictions);
        let Some(primary) = predictions.first() else {
            return Ok(None);
        };
        let primary_starter = !primary.baseline_available;
        let primary_probability = primary
            .improvement_probability
            .unwrap_or_else(|| primary.starter_probability.unwrap_or(0.0));
        let primary_expected_gain = primary.expected_positive_gain.unwrap_or(0.0);
        let primary_target_id = primary.target_id.clone();
        Ok(Some(EnhanceCandidate {
            artifact_id: artifact.id.clone(),
            set_key: artifact.set_key.clone(),
            slot: artifact.slot,
            rarity: artifact.rarity,
            level: artifact.level,
            main_stat: artifact.main_stat,
            max_level: planned.max_level,
            next_checkpoint: planned.next_checkpoint,
            exact_rolls: planned.exact_rolls,
            missing_rolls: planned.missing_rolls,
            predictions,
            primary_target_id,
            primary_expected_gain,
            primary_probability,
            primary_starter,
        }))
    }

    fn predict_for_target(
        &mut self,
        target_idx: usize,
        target: &BuildTarget,
        runtime: &TargetRuntime,
        artifact: &Artifact,
        planned: &PlannedEnhancement,
        metrics: &ArtifactMetrics,
    ) -> Result<Option<EnhancePrediction>, EngineError> {
        let pattern = &planned.pattern;
        if !runtime.baseline_available {
            let scalar = self.scalar_distribution(target_idx, target, pattern)?;
            let (starter_probability, min_slot, max_slot) =
                evaluate_starter(&scalar, metrics, self.config.starter_threshold);
            if starter_probability <= 1e-4 {
                return Ok(None);
            }
            return Ok(Some(EnhancePrediction {
                target_id: target.target_id.clone(),
                character_key: target.character_key.clone(),
                purpose: target.purpose.clone(),
                baseline_available: false,
                baseline_score: None,
                improvement_probability: None,
                expected_positive_gain: None,
                starter_probability: Some(starter_probability),
                starter_threshold: self.config.starter_threshold,
                threshold_slot_score: self.config.starter_threshold,
                max_gain: max_slot,
                next_checkpoint: planned.next_checkpoint,
                distribution_states: scalar.states,
                bounds: planned.missing_rolls.then_some(EnhanceBounds {
                    min_slot_score: min_slot,
                    max_slot_score: max_slot,
                    probability_lower: starter_probability,
                    probability_upper: starter_probability,
                    expected_gain_lower: 0.0,
                    expected_gain_upper: max_slot,
                }),
            }));
        }
        let forced = self.forced_frontier(target_idx, runtime, artifact, pattern);
        if forced.all_states.is_empty() {
            return Ok(None);
        }
        let max_other_crit = forced
            .all_states
            .iter()
            .map(|state| state.crit_sum)
            .fold(0.0, f64::max);
        let cap_risk = target.crit_rate_cap.is_some_and(|cap| {
            self.candidate_max_crit_rate(artifact, planned) + max_other_crit > cap + EPSILON
        });
        let er_required = target.energy_recharge_min.is_some();
        let prediction_kind = if cap_risk {
            PredictionKind::Effect
        } else if er_required {
            PredictionKind::Pair
        } else {
            PredictionKind::Scalar
        };
        let mut prediction = match prediction_kind {
            PredictionKind::Scalar => {
                let scalar = self.scalar_distribution(target_idx, target, pattern)?;
                let other_score = forced.best_score_ignoring_er().unwrap_or(f64::NEG_INFINITY);
                if !other_score.is_finite() {
                    return Ok(None);
                }
                evaluate_solved_scalar(&scalar, metrics, other_score, runtime.baseline_score)
            }
            PredictionKind::Pair => {
                let pair = self.pair_distribution(target_idx, target, pattern)?;
                evaluate_solved_pair(
                    &pair,
                    metrics,
                    &forced,
                    target.energy_recharge_min.unwrap_or(0.0),
                    runtime.baseline_score,
                )
            }
            PredictionKind::Effect => {
                let effect = self.effect_distribution(target_idx, target, pattern)?;
                evaluate_solved_effect(&effect, metrics, &forced, target, runtime.baseline_score)
            }
        };
        if prediction.improvement_probability <= 1e-4 || prediction.expected_positive_gain <= 1e-4 {
            return Ok(None);
        }
        if planned.missing_rolls {
            prediction.bounds = Some(EnhanceBounds {
                min_slot_score: prediction.min_slot_score,
                max_slot_score: prediction.max_slot_score,
                probability_lower: prediction.improvement_probability,
                probability_upper: prediction.improvement_probability,
                expected_gain_lower: prediction.expected_positive_gain,
                expected_gain_upper: prediction.expected_positive_gain,
            });
        }
        Ok(Some(EnhancePrediction {
            target_id: target.target_id.clone(),
            character_key: target.character_key.clone(),
            purpose: target.purpose.clone(),
            baseline_available: true,
            baseline_score: Some(runtime.baseline_score),
            improvement_probability: Some(prediction.improvement_probability),
            expected_positive_gain: Some(prediction.expected_positive_gain),
            starter_probability: None,
            starter_threshold: self.config.starter_threshold,
            threshold_slot_score: prediction.threshold_slot_score,
            max_gain: prediction.max_gain,
            next_checkpoint: planned.next_checkpoint,
            distribution_states: prediction.states,
            bounds: prediction.bounds,
        }))
    }

    fn candidate_max_crit_rate(&self, artifact: &Artifact, planned: &PlannedEnhancement) -> f64 {
        let rarity = rarity_from_u8(artifact.rarity).unwrap_or(Rarity::One);
        let main_crit = if artifact.main_stat == StatKey::CritRate {
            self.scoring
                .main_stat_value(artifact.slot, rarity, planned.max_level, artifact.main_stat)
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let current_crit = artifact
            .substats
            .iter()
            .filter(|substat| substat.key == StatKey::CritRate)
            .map(current_substat_value)
            .sum::<f64>();
        let max_tier = self
            .scoring
            .substat_reference(rarity, StatKey::CritRate)
            .map_or(0.0, |reference| reference.max);
        let pattern = &planned.pattern;
        let activation_can_add_crit = match &pattern.activation {
            ActivationKey::Uniform { key } | ActivationKey::Exact { key, .. } => {
                *key == StatKey::CritRate
            }
            ActivationKey::Unknown => {
                !pattern.active_keys.contains(&StatKey::CritRate)
                    && artifact.main_stat != StatKey::CritRate
            }
            ActivationKey::None => false,
        };
        let crit_line_present =
            pattern.active_keys.contains(&StatKey::CritRate) || activation_can_add_crit;
        let mut max_rolls = 0.0;
        if pattern.activation == ActivationKey::None {
            if pattern.active_keys.contains(&StatKey::CritRate) {
                max_rolls += f64::from(pattern.normal_rolls);
            }
        } else {
            if crit_line_present {
                max_rolls += f64::from(pattern.normal_rolls);
            }
            if activation_can_add_crit {
                let activation_tier = self
                    .scoring
                    .substat_reference(rarity, StatKey::CritRate)
                    .map_or(0.0, |reference| reference.max);
                let _ = activation_tier;
                max_rolls += 1.0;
            }
        }
        main_crit + current_crit + max_rolls * max_tier
    }

    fn scalar_distribution(
        &mut self,
        target_idx: usize,
        target: &BuildTarget,
        pattern: &PatternKey,
    ) -> Result<Rc<ScalarDistribution>, EngineError> {
        let key = (target_idx, pattern.clone());
        if let Some(found) = self.scalar_cache.get(&key) {
            return Ok(Rc::clone(found));
        }
        let computed = self.compute_scalar_distribution(target_idx, target, pattern)?;
        let (entries, states) = computed;
        let distribution = Rc::new(ScalarDistribution {
            states,
            ..ScalarDistribution::from_entries(entries)
        });
        self.scalar_cache.insert(key, Rc::clone(&distribution));
        Ok(distribution)
    }

    fn compute_scalar_distribution(
        &mut self,
        target_idx: usize,
        target: &BuildTarget,
        pattern: &PatternKey,
    ) -> Result<(Vec<(i64, f64)>, usize), EngineError> {
        let branches = activation_branches(self.scoring, pattern)?;
        if branches.is_empty() {
            let lines = four_keys(&pattern.active_keys)?;
            let normal = self.normal_scalar(
                target_idx,
                target,
                pattern.rarity,
                lines,
                pattern.normal_rolls,
            )?;
            let states = normal.len();
            return Ok(((*normal).clone(), states));
        }
        let active = pattern.active_keys.clone();
        let mut merged: BTreeMap<i64, f64> = BTreeMap::new();
        for (branch_key, key_probability, values) in branches {
            let mut keys = active.clone();
            keys.push(branch_key);
            keys.sort_unstable();
            let lines = four_keys(&keys)?;
            let normal = self.normal_scalar(
                target_idx,
                target,
                pattern.rarity,
                lines,
                pattern.normal_rolls,
            )?;
            for &(value, value_probability) in &values {
                let delta = self.scalar_delta(target, pattern.rarity, branch_key, value)?;
                let probability = key_probability * value_probability;
                for &(normal_delta, normal_probability) in normal.as_ref() {
                    let combined = ScalarDelta(normal_delta).add(ScalarDelta(delta)).0;
                    *merged.entry(combined).or_insert(0.0) += probability * normal_probability;
                }
            }
        }
        let entries: Vec<(i64, f64)> = merged.into_iter().collect();
        let states = entries.len();
        Ok((entries, states))
    }

    fn scalar_delta(
        &self,
        target: &BuildTarget,
        rarity: u8,
        stat: StatKey,
        value: f64,
    ) -> Result<i64, EngineError> {
        let _ = rarity_from_u8(rarity)?;
        let effect = substat_effect(self.scoring, target, stat, value)?;
        Ok(scale_weight(effect.noncrit + effect.crit))
    }

    fn normal_scalar(
        &mut self,
        target_idx: usize,
        target: &BuildTarget,
        rarity: u8,
        lines: [StatKey; 4],
        rolls: u8,
    ) -> Result<Rc<Vec<(i64, f64)>>, EngineError> {
        let key = (target_idx, rarity, lines, rolls);
        if let Some(found) = self.normal_scalar_cache.get(&key) {
            return Ok(Rc::clone(found));
        }
        let rarity_enum = rarity_from_u8(rarity)?;
        let mut one_step: BTreeMap<i64, f64> = BTreeMap::new();
        for stat in lines {
            let tiers = substat_tiers(self.scoring, rarity_enum, stat)?;
            let probability = 0.25 / tiers.len().max(1) as f64;
            for value in tiers {
                let delta = self.scalar_delta(target, rarity, stat, value)?;
                *one_step.entry(delta).or_insert(0.0) += probability;
            }
        }
        let base: Vec<(i64, f64)> = one_step.into_iter().collect();
        let mut distribution = vec![(0_i64, 1.0_f64)];
        for _ in 0..rolls {
            distribution = self.scalar_convolver.convolve(&distribution, &base);
        }
        let rc = Rc::new(distribution);
        self.normal_scalar_cache.insert(key, Rc::clone(&rc));
        Ok(rc)
    }

    fn pair_distribution(
        &mut self,
        target_idx: usize,
        target: &BuildTarget,
        pattern: &PatternKey,
    ) -> Result<Rc<PairDistribution>, EngineError> {
        let key = (target_idx, pattern.clone());
        if let Some(found) = self.pair_cache.get(&key) {
            return Ok(Rc::clone(found));
        }
        let entries = self.compute_pair_entries(target_idx, target, pattern)?;
        let distribution = Rc::new(PairDistribution::from_entries(entries));
        self.pair_cache.insert(key, Rc::clone(&distribution));
        Ok(distribution)
    }

    fn compute_pair_entries(
        &mut self,
        target_idx: usize,
        target: &BuildTarget,
        pattern: &PatternKey,
    ) -> Result<Vec<(PairDelta, f64)>, EngineError> {
        let branches = activation_branches(self.scoring, pattern)?;
        let mut merged: BTreeMap<PairDelta, f64> = BTreeMap::new();
        if branches.is_empty() {
            let lines = four_keys(&pattern.active_keys)?;
            let normal = self.normal_pair(
                target_idx,
                target,
                pattern.rarity,
                lines,
                pattern.normal_rolls,
            )?;
            for (delta, probability) in normal.as_ref() {
                *merged.entry(*delta).or_insert(0.0) += *probability;
            }
            return Ok(normal.as_ref().clone());
        }
        let active = pattern.active_keys.clone();
        for (branch_key, key_probability, values) in branches {
            let mut keys = active.clone();
            keys.push(branch_key);
            keys.sort_unstable();
            let lines = four_keys(&keys)?;
            let normal = self.normal_pair(
                target_idx,
                target,
                pattern.rarity,
                lines,
                pattern.normal_rolls,
            )?;
            for &(value, value_probability) in &values {
                let delta = self.pair_delta(target, branch_key, value)?;
                let probability = key_probability * value_probability;
                for (normal_delta, normal_probability) in normal.as_ref() {
                    let combined = normal_delta.add(delta);
                    *merged.entry(combined).or_insert(0.0) += probability * normal_probability;
                }
            }
        }
        Ok(merged.into_iter().collect())
    }

    fn pair_delta(
        &self,
        target: &BuildTarget,
        stat: StatKey,
        value: f64,
    ) -> Result<PairDelta, EngineError> {
        let effect = substat_effect(self.scoring, target, stat, value)?;
        Ok(PairDelta {
            weighted: scale_weight(effect.noncrit + effect.crit),
            er: scale_value(effect.er),
        })
    }

    fn normal_pair(
        &mut self,
        target_idx: usize,
        target: &BuildTarget,
        rarity: u8,
        lines: [StatKey; 4],
        rolls: u8,
    ) -> Result<Rc<Vec<(PairDelta, f64)>>, EngineError> {
        let key = (target_idx, rarity, lines, rolls);
        if let Some(found) = self.normal_pair_cache.get(&key) {
            return Ok(Rc::clone(found));
        }
        let rarity_enum = rarity_from_u8(rarity)?;
        let mut one_step: BTreeMap<PairDelta, f64> = BTreeMap::new();
        for stat in lines {
            let tiers = substat_tiers(self.scoring, rarity_enum, stat)?;
            let probability = 0.25 / tiers.len().max(1) as f64;
            for value in tiers {
                let delta = self.pair_delta(target, stat, value)?;
                *one_step.entry(delta).or_insert(0.0) += probability;
            }
        }
        let base: Vec<(PairDelta, f64)> = one_step.into_iter().collect();
        let mut distribution: Vec<(PairDelta, f64)> = vec![(PairDelta::zero(), 1.0)];
        for _ in 0..rolls {
            distribution = fold_generic(&distribution, &base);
        }
        let rc = Rc::new(distribution);
        self.normal_pair_cache.insert(key, Rc::clone(&rc));
        Ok(rc)
    }

    fn effect_distribution(
        &mut self,
        target_idx: usize,
        target: &BuildTarget,
        pattern: &PatternKey,
    ) -> Result<Rc<EffectDistribution>, EngineError> {
        let key = (target_idx, pattern.clone());
        if let Some(found) = self.effect_cache.get(&key) {
            return Ok(Rc::clone(found));
        }
        let entries = self.compute_effect_entries(target_idx, target, pattern)?;
        let distribution = Rc::new(EffectDistribution { entries });
        self.effect_cache.insert(key, Rc::clone(&distribution));
        Ok(distribution)
    }

    fn compute_effect_entries(
        &mut self,
        target_idx: usize,
        target: &BuildTarget,
        pattern: &PatternKey,
    ) -> Result<Vec<(EffectDelta, f64)>, EngineError> {
        let branches = activation_branches(self.scoring, pattern)?;
        if branches.is_empty() {
            let lines = four_keys(&pattern.active_keys)?;
            let normal = self.normal_effect(
                target_idx,
                target,
                pattern.rarity,
                lines,
                pattern.normal_rolls,
            )?;
            return Ok(normal.as_ref().clone());
        }
        let active = pattern.active_keys.clone();
        let mut merged: BTreeMap<EffectDelta, f64> = BTreeMap::new();
        for (branch_key, key_probability, values) in branches {
            let mut keys = active.clone();
            keys.push(branch_key);
            keys.sort_unstable();
            let lines = four_keys(&keys)?;
            let normal = self.normal_effect(
                target_idx,
                target,
                pattern.rarity,
                lines,
                pattern.normal_rolls,
            )?;
            for &(value, value_probability) in &values {
                let delta = self.effect_delta(target, branch_key, value)?;
                let probability = key_probability * value_probability;
                for (normal_delta, normal_probability) in normal.as_ref() {
                    let combined = normal_delta.add(delta);
                    *merged.entry(combined).or_insert(0.0) += probability * normal_probability;
                }
            }
        }
        Ok(merged.into_iter().collect())
    }

    fn effect_delta(
        &self,
        target: &BuildTarget,
        stat: StatKey,
        value: f64,
    ) -> Result<EffectDelta, EngineError> {
        let effect = substat_effect(self.scoring, target, stat, value)?;
        Ok(EffectDelta {
            noncrit: scale_weight(effect.noncrit),
            crit: scale_weight(effect.crit),
            crit_rate: scale_value(effect.crit_rate),
            er: scale_value(effect.er),
        })
    }

    fn normal_effect(
        &mut self,
        target_idx: usize,
        target: &BuildTarget,
        rarity: u8,
        lines: [StatKey; 4],
        rolls: u8,
    ) -> Result<Rc<Vec<(EffectDelta, f64)>>, EngineError> {
        let key = (target_idx, rarity, lines, rolls);
        if let Some(found) = self.normal_effect_cache.get(&key) {
            return Ok(Rc::clone(found));
        }
        let rarity_enum = rarity_from_u8(rarity)?;
        let mut one_step: BTreeMap<EffectDelta, f64> = BTreeMap::new();
        for stat in lines {
            let tiers = substat_tiers(self.scoring, rarity_enum, stat)?;
            let probability = 0.25 / tiers.len().max(1) as f64;
            for value in tiers {
                let delta = self.effect_delta(target, stat, value)?;
                *one_step.entry(delta).or_insert(0.0) += probability;
            }
        }
        let base: Vec<(EffectDelta, f64)> = one_step.into_iter().collect();
        let mut distribution: Vec<(EffectDelta, f64)> = vec![(EffectDelta::zero(), 1.0)];
        for _ in 0..rolls {
            distribution = fold_generic(&distribution, &base);
        }
        let rc = Rc::new(distribution);
        self.normal_effect_cache.insert(key, Rc::clone(&rc));
        Ok(rc)
    }

    fn forced_frontier(
        &mut self,
        target_idx: usize,
        runtime: &TargetRuntime,
        artifact: &Artifact,
        _pattern: &PatternKey,
    ) -> Rc<ForcedFrontier> {
        let forced_slot_idx = slot_index(artifact.slot);
        let key = (target_idx, forced_slot_idx, artifact.set_key.clone());
        if let Some(found) = self.forced_frontier_cache.get(&key) {
            return Rc::clone(found);
        }
        let mut all_states = Vec::new();
        let modes = mode_keys(
            &runtime.target.set_constraint,
            &artifact.set_key,
            forced_slot_idx,
        );
        for categories in modes {
            let frontier = self.mode_frontier(target_idx, runtime, forced_slot_idx, categories);
            all_states.extend(frontier.states.iter().copied());
        }
        let frontier = Rc::new(ForcedFrontier::from_states(all_states));
        self.forced_frontier_cache.insert(key, Rc::clone(&frontier));
        frontier
    }

    fn mode_frontier(
        &mut self,
        target_idx: usize,
        runtime: &TargetRuntime,
        forced_slot_idx: usize,
        categories: [Option<ArtifactSetKey>; 4],
    ) -> Rc<ModeFrontier> {
        let cache_key = (target_idx, forced_slot_idx, categories.clone());
        if let Some(found) = self.mode_frontier_cache.get(&cache_key) {
            return Rc::clone(found);
        }
        let other_slots: Vec<usize> = (0..SlotKey::ALL.len())
            .filter(|index| *index != forced_slot_idx)
            .collect();
        let mut option_lists: Vec<Rc<Vec<SlotOption>>> = Vec::with_capacity(4);
        for (position, slot_idx) in other_slots.iter().enumerate() {
            let category = categories.get(position).and_then(Option::as_ref).cloned();
            let slot_options = self.slot_options(target_idx, runtime, *slot_idx, category);
            option_lists.push(slot_options);
        }
        let mut states: Vec<PartialState> = vec![PartialState {
            slots: Vec::with_capacity(4),
            er_sum: 0.0,
            crit_sum: 0.0,
            score_sum: 0.0,
        }];
        for options in &option_lists {
            if options.is_empty() {
                let empty = Rc::new(ModeFrontier::default());
                self.mode_frontier_cache
                    .insert(cache_key, Rc::clone(&empty));
                return empty;
            }
            let mut next = Vec::with_capacity(states.len().saturating_mul(options.len()));
            for state in &states {
                for option in options.as_ref() {
                    let mut slots = state.slots.clone();
                    slots.push(*option);
                    next.push(PartialState {
                        slots,
                        er_sum: state.er_sum + option.er_total,
                        crit_sum: state.crit_sum + option.crit_rate_total,
                        score_sum: state.score_sum + option.score,
                    });
                }
            }
            states = prune_partial_states(next);
        }
        let states: Vec<OtherState> = states
            .into_iter()
            .filter_map(|partial| {
                let slots: [SlotOption; 4] = [
                    *partial.slots.first()?,
                    *partial.slots.get(1)?,
                    *partial.slots.get(2)?,
                    *partial.slots.get(3)?,
                ];
                Some(OtherState {
                    slots,
                    er_sum: partial.er_sum,
                    crit_sum: partial.crit_sum,
                    score_sum: partial.score_sum,
                })
            })
            .collect();
        let frontier = Rc::new(ModeFrontier { states });
        self.mode_frontier_cache
            .insert(cache_key, Rc::clone(&frontier));
        frontier
    }

    fn slot_options(
        &mut self,
        target_idx: usize,
        runtime: &TargetRuntime,
        slot_idx: usize,
        category: Option<ArtifactSetKey>,
    ) -> Rc<Vec<SlotOption>> {
        let cache_key = (target_idx, slot_idx, category.clone());
        if let Some(found) = self.slot_options_cache.get(&cache_key) {
            return Rc::clone(found);
        }
        let mut seen: BTreeMap<(i64, i64, i64, i64, i64), SlotOption> = BTreeMap::new();
        for info in &runtime.maxed_infos {
            if info.slot_idx != slot_idx {
                continue;
            }
            if let Some(required) = &category
                && &info.set_key != required
            {
                continue;
            }
            let option = info.option;
            let metric_key = (
                scale_weight(option.main_match),
                scale_weight(option.noncrit),
                scale_weight(option.crit),
                scale_value(option.crit_rate_total),
                scale_value(option.er_total),
            );
            seen.entry(metric_key).or_insert(option);
        }
        let all_options: Vec<SlotOption> = seen.values().copied().collect();
        let mut options = all_options.clone();
        options.sort_by(|left, right| {
            right
                .score
                .total_cmp(&left.score)
                .then_with(|| right.er_total.total_cmp(&left.er_total))
        });
        options.truncate(24);
        let mut extra_er = all_options
            .iter()
            .copied()
            .filter(|option| !options.iter().any(|existing| same_option(existing, option)))
            .collect::<Vec<_>>();
        extra_er.sort_by(|left, right| {
            right
                .er_total
                .total_cmp(&left.er_total)
                .then_with(|| right.score.total_cmp(&left.score))
        });
        extra_er.truncate(8);
        for option in extra_er {
            options.push(option);
        }
        let mut extra_noncrit = all_options
            .iter()
            .copied()
            .filter(|option| !options.iter().any(|existing| same_option(existing, option)))
            .collect::<Vec<_>>();
        extra_noncrit.sort_by(|left, right| right.noncrit.total_cmp(&left.noncrit));
        extra_noncrit.truncate(4);
        for option in extra_noncrit {
            options.push(option);
        }
        let rc = Rc::new(options);
        self.slot_options_cache.insert(cache_key, Rc::clone(&rc));
        rc
    }
}

fn same_option(left: &SlotOption, right: &SlotOption) -> bool {
    (left.main_match - right.main_match).abs() <= EPSILON
        && (left.noncrit - right.noncrit).abs() <= EPSILON
        && (left.crit - right.crit).abs() <= EPSILON
        && (left.crit_rate_total - right.crit_rate_total).abs() <= EPSILON
        && (left.er_total - right.er_total).abs() <= EPSILON
}

struct PartialState {
    slots: Vec<SlotOption>,
    er_sum: f64,
    crit_sum: f64,
    score_sum: f64,
}

impl PartialState {
    fn score_sum_at(&self, scale: f64) -> f64 {
        self.slots.iter().map(|option| option.score_at(scale)).sum()
    }
}

fn prune_partial_states(mut states: Vec<PartialState>) -> Vec<PartialState> {
    if states.len() <= 1 {
        return states;
    }
    states.sort_by(|left, right| {
        right
            .er_sum
            .total_cmp(&left.er_sum)
            .then_with(|| left.score_sum_at(0.0).total_cmp(&right.score_sum_at(0.0)))
            .then_with(|| left.score_sum.total_cmp(&right.score_sum))
    });
    let mut kept: Vec<PartialState> = Vec::new();
    for state in states {
        let dominated = kept
            .iter()
            .any(|candidate| dominates_partial(candidate, &state));
        if !dominated {
            kept.retain(|candidate| !dominates_partial(&state, candidate));
            kept.push(state);
        }
    }
    kept
}

fn dominates_partial(left: &PartialState, right: &PartialState) -> bool {
    if left.er_sum + EPSILON < right.er_sum {
        return false;
    }
    for scale in [0.0, 0.5, 1.0] {
        if left.score_sum_at(scale) + EPSILON < right.score_sum_at(scale) {
            return false;
        }
    }
    true
}

fn fold_generic<K: DeltaKey>(left: &[(K, f64)], right: &[(K, f64)]) -> Vec<(K, f64)> {
    let mut merged: BTreeMap<K, f64> = BTreeMap::new();
    for &(left_key, left_probability) in left {
        for &(right_key, right_probability) in right {
            *merged.entry(left_key.add(right_key)).or_insert(0.0) +=
                left_probability * right_probability;
        }
    }
    merged
        .into_iter()
        .filter(|(_, probability)| *probability > 0.0)
        .collect()
}

fn four_keys(keys: &[StatKey]) -> Result<[StatKey; 4], EngineError> {
    let mut sorted = keys.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    if sorted.len() != 4 {
        return Err(EngineError::InvalidArtifact(
            "enhancement distribution requires four distinct substat keys".into(),
        ));
    }
    Ok([sorted[0], sorted[1], sorted[2], sorted[3]])
}

fn mode_keys(
    constraint: &SetConstraint,
    candidate_set: &ArtifactSetKey,
    _forced_slot_idx: usize,
) -> Vec<[Option<ArtifactSetKey>; 4]> {
    match constraint {
        SetConstraint::Any => vec![[None, None, None, None]],
        SetConstraint::FourPiece { set_key } => {
            if candidate_set == set_key {
                let mut modes = Vec::with_capacity(4);
                for free in 0..4 {
                    let categories =
                        std::array::from_fn(|index| (index != free).then(|| set_key.clone()));
                    modes.push(categories);
                }
                modes
            } else {
                vec![std::array::from_fn(|_| Some(set_key.clone()))]
            }
        }
        SetConstraint::TwoPlusTwo { first, second } => {
            let candidate_first = candidate_set == first;
            let candidate_second = candidate_set == second;
            let need_first = 2 - usize::from(candidate_first);
            let need_second = 2 - usize::from(candidate_second);
            let mut modes = Vec::new();
            let positions: [usize; 4] = [0, 1, 2, 3];
            for first_mask in 0..16_usize {
                let first_positions: Vec<usize> = positions
                    .iter()
                    .copied()
                    .filter(|index| (first_mask & (1 << index)) != 0)
                    .collect();
                if first_positions.len() != need_first {
                    continue;
                }
                let remaining: Vec<usize> = positions
                    .iter()
                    .copied()
                    .filter(|index| !first_positions.contains(index))
                    .collect();
                let second_count = remaining.len();
                if need_second > second_count
                    || remaining.len() != need_second + (4 - need_first - need_second)
                {
                    // free slots remain; choose need_second of remaining for second
                }
                let free_slots = 4usize.saturating_sub(need_first + need_second);
                let second_needed = need_second;
                for second_mask in 0..(1_u32 << remaining.len()) {
                    let second_positions: Vec<usize> = remaining
                        .iter()
                        .enumerate()
                        .filter(|(bit, _)| (second_mask & (1 << bit)) != 0)
                        .map(|(_, index)| *index)
                        .collect();
                    if second_positions.len() != second_needed {
                        continue;
                    }
                    let left_count = remaining.len() - second_needed;
                    if left_count != free_slots {
                        continue;
                    }
                    let mut categories: [Option<ArtifactSetKey>; 4] = std::array::from_fn(|_| None);
                    for index in &first_positions {
                        if let Some(cell) = categories.get_mut(*index) {
                            *cell = Some(first.clone());
                        }
                    }
                    for index in &second_positions {
                        if let Some(cell) = categories.get_mut(*index) {
                            *cell = Some(second.clone());
                        }
                    }
                    if !modes.contains(&categories) {
                        modes.push(categories);
                    }
                }
            }
            modes.sort_by(|left, right| {
                let left_text: Vec<String> = left
                    .iter()
                    .map(|item| item.as_ref().map_or_else(String::new, ToString::to_string))
                    .collect();
                let right_text: Vec<String> = right
                    .iter()
                    .map(|item| item.as_ref().map_or_else(String::new, ToString::to_string))
                    .collect();
                left_text.cmp(&right_text)
            });
            modes
        }
    }
}

struct SolvedPrediction {
    improvement_probability: f64,
    expected_positive_gain: f64,
    threshold_slot_score: f64,
    max_gain: f64,
    min_slot_score: f64,
    max_slot_score: f64,
    states: usize,
    bounds: Option<EnhanceBounds>,
}

fn slot_score_at_delta(base_weighted: f64, main_match: f64, delta_key: i64) -> f64 {
    let weighted = base_weighted + unscale_weight(delta_key);
    slot_normalized_score(main_match, weighted)
}

fn evaluate_scalar_profile(
    profile: &ScalarDistribution,
    base_weighted: f64,
    main_match: f64,
    other_score: f64,
    baseline_score: f64,
) -> (f64, f64, f64) {
    let states = profile.keys.len();
    if states == 0 || !other_score.is_finite() {
        return (0.0, 0.0, 0.0);
    }
    let new_score_at = |delta_key: i64| -> f64 {
        (other_score + slot_score_at_delta(base_weighted, main_match, delta_key)) / 5.0
    };
    let first = profile
        .keys
        .partition_point(|&key| new_score_at(key) <= baseline_score + EPSILON);
    if first >= states {
        return (0.0, 0.0, 0.0);
    }
    let saturation_start = ((FULL_SUBSTAT_ROLLS - base_weighted) * WEIGHT_SCALE).ceil() as i64;
    let sat_index = profile.keys.partition_point(|&key| key < saturation_start);
    let linear_start = first;
    let linear_end = sat_index.max(first).min(states);
    let mut expected = 0.0;
    if linear_end > linear_start {
        let probability =
            profile.tail_probability(linear_start) - profile.tail_probability(linear_end);
        let key_sum = profile.tail_key_sum(linear_start) - profile.tail_key_sum(linear_end);
        let constant = (other_score
            + 100.0
                * (MAIN_STAT_SCORE_SHARE * main_match
                    + SUBSTAT_SCORE_SHARE * base_weighted / FULL_SUBSTAT_ROLLS))
            / 5.0
            - baseline_score;
        let coefficient = 100.0 * SUBSTAT_SCORE_SHARE / (FULL_SUBSTAT_ROLLS * WEIGHT_SCALE) / 5.0;
        expected += constant * probability + coefficient * key_sum;
    }
    let saturated_start = linear_end;
    if saturated_start < states {
        let probability = profile.tail_probability(saturated_start);
        let saturated_slot = slot_normalized_score(main_match, FULL_SUBSTAT_ROLLS + 1.0);
        let gain = (other_score + saturated_slot) / 5.0 - baseline_score;
        if gain > EPSILON {
            expected += probability * gain;
        }
    }
    let probability = profile.tail_probability(first);
    let max_gain = (new_score_at(*profile.keys.last().unwrap_or(&0)) - baseline_score).max(0.0);
    let min_gain = (new_score_at(profile.keys[0]) - baseline_score).max(0.0);
    let _ = min_gain;
    (probability, expected.max(0.0), max_gain)
}

fn evaluate_starter(
    distribution: &ScalarDistribution,
    metrics: &ArtifactMetrics,
    threshold: f64,
) -> (f64, f64, f64) {
    let base_weighted = metrics.effect.noncrit + metrics.effect.crit;
    if distribution.keys.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let slot_at = |delta_key: i64| -> f64 {
        slot_score_at_delta(base_weighted, metrics.main_match, delta_key)
    };
    let first = distribution
        .keys
        .partition_point(|&key| slot_at(key) + EPSILON < threshold);
    let probability = distribution.tail_probability(first);
    let min_slot = slot_at(distribution.keys[0]);
    let max_slot = slot_at(*distribution.keys.last().unwrap_or(&0));
    (probability, min_slot, max_slot)
}

fn evaluate_solved_scalar(
    distribution: &ScalarDistribution,
    metrics: &ArtifactMetrics,
    other_score: f64,
    baseline_score: f64,
) -> SolvedPrediction {
    let base_weighted = metrics.effect.noncrit + metrics.effect.crit;
    let (probability, expected, max_gain) = evaluate_scalar_profile(
        distribution,
        base_weighted,
        metrics.main_match,
        other_score,
        baseline_score,
    );
    let min_slot = slot_score_at_delta(
        base_weighted,
        metrics.main_match,
        *distribution.keys.first().unwrap_or(&0),
    );
    let max_slot = slot_score_at_delta(
        base_weighted,
        metrics.main_match,
        *distribution.keys.last().unwrap_or(&0),
    );
    SolvedPrediction {
        improvement_probability: probability,
        expected_positive_gain: expected,
        threshold_slot_score: 5.0 * baseline_score - other_score,
        max_gain,
        min_slot_score: min_slot,
        max_slot_score: max_slot,
        states: distribution.states,
        bounds: None,
    }
}

fn evaluate_solved_pair(
    distribution: &PairDistribution,
    metrics: &ArtifactMetrics,
    forced: &ForcedFrontier,
    er_min: f64,
    baseline_score: f64,
) -> SolvedPrediction {
    let base_weighted = metrics.effect.noncrit + metrics.effect.crit;
    let mut probability: f64 = 0.0;
    let mut expected: f64 = 0.0;
    let mut max_gain: f64 = 0.0;
    let mut states = 0;
    let mut min_slot = f64::INFINITY;
    let mut max_slot = f64::NEG_INFINITY;
    let mut best_other = f64::NEG_INFINITY;
    for group in &distribution.groups {
        states += group.profile.states;
        let candidate_er = metrics.effect.er + unscale_value(group.er_key);
        let required = er_min - candidate_er;
        let other = forced.best_score_with_er(required);
        if let Some(other_score) = other {
            if other_score > best_other {
                best_other = other_score;
            }
            let (group_probability, group_expected, group_max_gain) = evaluate_scalar_profile(
                &group.profile,
                base_weighted,
                metrics.main_match,
                other_score,
                baseline_score,
            );
            probability += group_probability;
            expected += group_expected;
            max_gain = max_gain.max(group_max_gain);
            if let Some(&first_key) = group.profile.keys.first() {
                min_slot = min_slot.min(slot_score_at_delta(
                    base_weighted,
                    metrics.main_match,
                    first_key,
                ));
            }
            if let Some(&last_key) = group.profile.keys.last() {
                max_slot = max_slot.max(slot_score_at_delta(
                    base_weighted,
                    metrics.main_match,
                    last_key,
                ));
            }
        }
    }
    if !min_slot.is_finite() {
        min_slot = 0.0;
    }
    if !max_slot.is_finite() {
        max_slot = 0.0;
    }
    let threshold = if best_other.is_finite() {
        5.0 * baseline_score - best_other
    } else {
        f64::INFINITY
    };
    SolvedPrediction {
        improvement_probability: probability.clamp(0.0, 1.0),
        expected_positive_gain: expected.max(0.0),
        threshold_slot_score: threshold,
        max_gain,
        min_slot_score: min_slot,
        max_slot_score: max_slot,
        states,
        bounds: None,
    }
}

fn evaluate_solved_effect(
    distribution: &EffectDistribution,
    metrics: &ArtifactMetrics,
    forced: &ForcedFrontier,
    target: &BuildTarget,
    baseline_score: f64,
) -> SolvedPrediction {
    let mut probability = 0.0;
    let mut expected = 0.0;
    let mut max_gain: f64 = 0.0;
    let mut min_slot = f64::INFINITY;
    let mut max_slot = f64::NEG_INFINITY;
    let mut best_threshold_other = f64::NEG_INFINITY;
    let mut best_other_sum_any: Option<f64> = None;
    for (delta, outcome_probability) in &distribution.entries {
        if *outcome_probability <= 0.0 {
            continue;
        }
        let noncrit = metrics.effect.noncrit + unscale_weight(delta.noncrit);
        let crit = metrics.effect.crit + unscale_weight(delta.crit);
        let crit_rate_total = metrics.effect.crit_rate + unscale_value(delta.crit_rate);
        let er_total = metrics.effect.er + unscale_value(delta.er);
        let mut best: Option<(f64, f64)> = None;
        for state in &forced.all_states {
            if let Some(minimum) = target.energy_recharge_min
                && state.er_sum + er_total + EPSILON < minimum
            {
                continue;
            }
            let total_crit_rate = state.crit_sum + crit_rate_total;
            let scale = target.crit_rate_cap.map_or(1.0, |cap| {
                if total_crit_rate > cap + EPSILON && total_crit_rate > 0.0 {
                    (cap / total_crit_rate).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            });
            let candidate_slot = slot_normalized_score(metrics.main_match, noncrit + crit * scale);
            let new_score = (candidate_slot + state.score_sum_at(scale)) / 5.0;
            let gain = new_score - baseline_score;
            if best.is_none_or(|(_, existing)| gain > existing) {
                best = Some((new_score, gain));
            }
            let other_at_scale = state.score_sum_at(scale);
            if best_other_sum_any.is_none_or(|existing| other_at_scale > existing) {
                best_other_sum_any = Some(other_at_scale);
            }
            if scale >= 1.0 - EPSILON && state.score_sum > best_threshold_other {
                best_threshold_other = state.score_sum;
            }
        }
        if let Some((_, gain)) = best {
            let scale_for_score = 1.0;
            let slot = slot_normalized_score(metrics.main_match, noncrit + crit * scale_for_score);
            min_slot = min_slot.min(slot);
            max_slot = max_slot.max(slot);
            if gain > EPSILON {
                probability += outcome_probability;
                expected += outcome_probability * gain;
                max_gain = max_gain.max(gain);
            }
        }
    }
    if !min_slot.is_finite() {
        min_slot = 0.0;
    }
    if !max_slot.is_finite() {
        max_slot = 0.0;
    }
    let threshold_other = if best_threshold_other.is_finite() {
        Some(best_threshold_other)
    } else {
        best_other_sum_any
    };
    let threshold = threshold_other.map_or(f64::INFINITY, |other| 5.0 * baseline_score - other);
    SolvedPrediction {
        improvement_probability: probability.clamp(0.0, 1.0),
        expected_positive_gain: expected.max(0.0),
        threshold_slot_score: threshold,
        max_gain,
        min_slot_score: min_slot,
        max_slot_score: max_slot,
        states: distribution.entries.len(),
        bounds: None,
    }
}

enum PredictionKind {
    Scalar,
    Pair,
    Effect,
}

fn sort_predictions(predictions: &mut [EnhancePrediction]) {
    predictions.sort_by(|left, right| {
        let left_solved = left.baseline_available;
        let right_solved = right.baseline_available;
        right_solved.cmp(&left_solved).then_with(|| {
            if left_solved {
                let left_gain = left.expected_positive_gain.unwrap_or(0.0);
                let right_gain = right.expected_positive_gain.unwrap_or(0.0);
                right_gain
                    .total_cmp(&left_gain)
                    .then_with(|| {
                        right
                            .improvement_probability
                            .unwrap_or(0.0)
                            .total_cmp(&left.improvement_probability.unwrap_or(0.0))
                    })
                    .then_with(|| left.target_id.cmp(&right.target_id))
            } else {
                right
                    .starter_probability
                    .unwrap_or(0.0)
                    .total_cmp(&left.starter_probability.unwrap_or(0.0))
                    .then_with(|| left.target_id.cmp(&right.target_id))
            }
        })
    });
}

#[cfg(test)]
mod tests;
