//! Priority-ordered waterfall completion evaluation across characters.
//!
//! [`EvaluationEngine`] reuses the multi-demand optimizer with priority
//! allocation, then projects each character's solved five-slot build into an
//! overall completion score, per-slot scores, target gaps, and short-slot
//! markers. The same [`WaterfallEvaluation::baseline_score`] total provides the
//! whole-inventory baseline objective for later enhancement and resource
//! planning stages.

use std::collections::BTreeSet;

use genshin_data::keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey};
use serde::{Deserialize, Serialize};

use crate::{
    config::ScenarioPolicy,
    error::EngineError,
    model::{Artifact, ArtifactId},
    optimizer::{
        AllocationConflict, ArtifactOptimizer, DemandOutcome, InfeasibilityReason,
        OptimizationObjective, OptimizationRequest, OptimizationScenario, OptimizerConfig,
        SolveControl,
    },
};

const SLOT_COUNT: usize = 5;
const EPSILON: f64 = 1e-9;

/// Evaluation policy, thresholds, and optional simultaneous-use scenarios.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EvaluationConfig {
    /// Borrow and allocation strategy passed to the optimizer.
    pub policy: ScenarioPolicy,
    /// Objective optimized per character.
    pub objective: OptimizationObjective,
    /// Artifact instances excluded from every character.
    pub reserved_ids: BTreeSet<ArtifactId>,
    /// Optional simultaneous-use scenario groups.
    pub scenarios: Vec<OptimizationScenario>,
    /// Normalized slot score below which a slot is marked weak.
    pub weak_slot_threshold: f64,
    /// Target normalized score per slot; defaults to the 100 theoretical max.
    pub target_slot_score: f64,
}

impl Default for EvaluationConfig {
    fn default() -> Self {
        Self {
            policy: ScenarioPolicy::default(),
            objective: OptimizationObjective::default(),
            reserved_ids: BTreeSet::new(),
            scenarios: Vec::new(),
            weak_slot_threshold: 60.0,
            target_slot_score: 100.0,
        }
    }
}

impl EvaluationConfig {
    /// Validates score thresholds and policy.
    pub fn validate(&self) -> Result<(), EngineError> {
        self.policy.validate()?;
        if !self.weak_slot_threshold.is_finite()
            || !(0.0..=100.0).contains(&self.weak_slot_threshold)
        {
            return Err(EngineError::InvalidConfig(
                "weak_slot_threshold must be finite and in 0..=100".into(),
            ));
        }
        if !self.target_slot_score.is_finite() || !(0.0..=100.0).contains(&self.target_slot_score) {
            return Err(EngineError::InvalidConfig(
                "target_slot_score must be finite and in 0..=100".into(),
            ));
        }
        Ok(())
    }
}

/// One slot's completion score and shortfall in a waterfall evaluation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotCompletion {
    /// Artifact slot.
    pub slot: SlotKey,
    /// Assigned artifact identity when the character has a solved build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_id: Option<ArtifactId>,
    /// Assigned artifact set key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_key: Option<ArtifactSetKey>,
    /// Assigned artifact main stat key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_stat: Option<StatKey>,
    /// Assigned artifact rarity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarity: Option<u8>,
    /// Assigned artifact enhancement level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    /// Character that owns a borrowed artifact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub borrowed_from: Option<CharacterKey>,
    /// Weighted effective substat rolls for this slot.
    pub weighted_rolls: f64,
    /// Normalized main-plus-substat slot score in `0..=100`.
    pub normalized_score: f64,
    /// Configured target normalized score for one slot.
    pub target_score: f64,
    /// Positive gap below the configured target score.
    pub gap_to_target: f64,
    /// Whether `normalized_score` is below the configured weak-slot threshold.
    pub weak: bool,
}

/// Completion status for one character demand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum CompletionStatus {
    /// A feasible five-slot build was assigned.
    Solved,
    /// The optimizer could not satisfy every hard constraint.
    Infeasible {
        /// Specific infeasibility reason.
        reason: InfeasibilityReason,
    },
    /// Cancellation interrupted evaluation.
    Cancelled,
}

/// Waterfall completion projection for one character demand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterCompletion {
    /// Build target identity.
    pub target_id: String,
    /// Character key owning this demand.
    pub character_key: CharacterKey,
    /// Character purpose label from the build target.
    pub purpose: String,
    /// Target priority; lower numbers are allocated first.
    pub priority: u32,
    /// Solved, infeasible, or cancelled status.
    pub status: CompletionStatus,
    /// Overall normalized completion in `0..=100`, zero when unsolved.
    pub overall_completion: f64,
    /// Combined weighted effective substat rolls across five slots.
    pub overall_weighted_rolls: f64,
    /// Positive gap from `overall_completion` to the target score.
    pub overall_gap_to_target: f64,
    /// Five slot projections in `SlotKey::ALL` order.
    pub slots: Vec<SlotCompletion>,
    /// Slot with the lowest normalized score, if solved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weakest_slot: Option<SlotKey>,
    /// Every solved slot below the weak-slot threshold, in slot order.
    pub weak_slots: Vec<SlotKey>,
    /// Weighted effective rolls of the character's current equipment.
    pub baseline_weighted_rolls: f64,
    /// Normalized score of the character's current equipment.
    pub baseline_normalized_score: f64,
    /// Optimized weighted rolls minus the current-equipment baseline.
    pub delta_weighted_rolls: f64,
    /// Optimized completion minus the current-equipment baseline.
    pub delta_normalized_score: f64,
    /// Distinct owners of borrowed artifacts, sorted by key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub borrowed_owners: Vec<CharacterKey>,
}

/// Complete waterfall evaluation across all requested characters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaterfallEvaluation {
    /// Policy used for allocation.
    pub policy: ScenarioPolicy,
    /// Objective optimized per character.
    pub objective: OptimizationObjective,
    /// One completion projection per character in priority order.
    pub characters: Vec<CharacterCompletion>,
    /// Whole-inventory baseline objective `F(I)`: sum of character completions.
    pub baseline_score: f64,
    /// Sum of weighted effective substat rolls across solved characters.
    pub total_weighted_rolls: f64,
    /// Conflicts detected when an independent allocation policy is configured.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<AllocationConflict>,
    /// Whether cancellation interrupted the evaluation.
    pub cancelled: bool,
    /// Total branch-and-bound nodes visited.
    pub nodes_explored: u64,
    /// Total complete combinations scored.
    pub combinations_evaluated: u64,
}

/// Priority waterfall completion evaluator backed by the optimizer engine.
#[derive(Clone, Debug)]
pub struct EvaluationEngine {
    optimizer: ArtifactOptimizer,
}

impl EvaluationEngine {
    /// Wraps one configured artifact optimizer.
    pub fn new(optimizer: ArtifactOptimizer) -> Self {
        Self { optimizer }
    }

    /// Creates an evaluator with baseline scoring tables and default search config.
    pub fn baseline() -> Result<Self, EngineError> {
        Ok(Self::new(ArtifactOptimizer::baseline()?))
    }

    /// Creates an evaluator with baseline scoring tables and a custom search config.
    pub fn with_config(config: OptimizerConfig) -> Result<Self, EngineError> {
        Ok(Self::new(ArtifactOptimizer::new(
            crate::scoring::ScoringEngine::baseline()?,
            config,
        )))
    }

    /// Returns the wrapped artifact optimizer.
    pub fn optimizer(&self) -> &ArtifactOptimizer {
        &self.optimizer
    }

    /// Evaluates all targets with cancellation and progress support.
    pub fn evaluate(
        &self,
        inventory: &[Artifact],
        targets: &[crate::builds::BuildTarget],
        config: &EvaluationConfig,
        control: &SolveControl<'_>,
    ) -> Result<WaterfallEvaluation, EngineError> {
        config.validate()?;
        let request = OptimizationRequest {
            demands: targets.to_vec(),
            scenarios: config.scenarios.clone(),
            policy: config.policy,
            objective: config.objective,
            reserved_ids: config.reserved_ids.clone(),
        };
        let result = self
            .optimizer
            .solve_with_control(inventory, &request, control)?;
        let mut purposes: Vec<&str> = targets
            .iter()
            .map(|target| target.purpose.as_str())
            .collect();
        let mut completions = Vec::with_capacity(result.demands.len());
        for (index, solution) in result.demands.iter().enumerate() {
            let purpose = purposes.get(index).map_or("", |value| *value).to_owned();
            let completion = project_completion(solution, &purpose, config);
            completions.push(completion);
        }
        purposes.clear();
        completions.sort_by(|left, right| {
            left.priority
                .cmp(&right.priority)
                .then_with(|| left.target_id.cmp(&right.target_id))
        });

        let baseline_score = completions
            .iter()
            .map(|completion| completion.overall_completion)
            .sum();
        let total_weighted_rolls = completions
            .iter()
            .map(|completion| completion.overall_weighted_rolls)
            .sum();

        Ok(WaterfallEvaluation {
            policy: result.policy,
            objective: result.objective,
            characters: completions,
            baseline_score,
            total_weighted_rolls,
            conflicts: result.conflicts,
            cancelled: result.cancelled,
            nodes_explored: result.nodes_explored,
            combinations_evaluated: result.combinations_evaluated,
        })
    }

    /// Evaluates all targets without cancellation or progress reporting.
    pub fn evaluate_baseline(
        &self,
        inventory: &[Artifact],
        targets: &[crate::builds::BuildTarget],
        config: &EvaluationConfig,
    ) -> Result<WaterfallEvaluation, EngineError> {
        self.evaluate(inventory, targets, config, &SolveControl::new())
    }

    /// Returns only the whole-inventory baseline objective `F(I)`.
    pub fn baseline_score(
        &self,
        inventory: &[Artifact],
        targets: &[crate::builds::BuildTarget],
        config: &EvaluationConfig,
    ) -> Result<f64, EngineError> {
        Ok(self
            .evaluate_baseline(inventory, targets, config)?
            .baseline_score)
    }
}

fn project_completion(
    solution: &crate::optimizer::DemandSolution,
    purpose: &str,
    config: &EvaluationConfig,
) -> CharacterCompletion {
    let target_score = config.target_slot_score;
    match &solution.outcome {
        DemandOutcome::Solved { build } => {
            let mut slots = Vec::with_capacity(SLOT_COUNT);
            for slot in SlotKey::ALL {
                let assignment = build
                    .assignments
                    .iter()
                    .find(|assignment| assignment.slot == *slot);
                let normalized_score = assignment.map_or(0.0, |item| item.normalized_score);
                let weak = normalized_score + EPSILON < config.weak_slot_threshold;
                slots.push(SlotCompletion {
                    slot: *slot,
                    artifact_id: assignment.map(|item| item.artifact_id.clone()),
                    set_key: assignment.map(|item| item.set_key.clone()),
                    main_stat: assignment.map(|item| item.main_stat),
                    rarity: assignment.map(|item| item.rarity),
                    level: assignment.map(|item| item.level),
                    borrowed_from: assignment.and_then(|item| item.borrowed_from.clone()),
                    weighted_rolls: assignment.map_or(0.0, |item| item.weighted_rolls),
                    normalized_score,
                    target_score,
                    gap_to_target: (target_score - normalized_score).max(0.0),
                    weak,
                });
            }
            let weakest_slot = slots
                .iter()
                .min_by(|left, right| left.normalized_score.total_cmp(&right.normalized_score))
                .map(|slot| slot.slot);
            let weak_slots = slots
                .iter()
                .filter(|slot| slot.weak)
                .map(|slot| slot.slot)
                .collect();
            CharacterCompletion {
                target_id: solution.target_id.clone(),
                character_key: solution.character_key.clone(),
                purpose: purpose.to_owned(),
                priority: solution.priority,
                status: CompletionStatus::Solved,
                overall_completion: build.normalized_score,
                overall_weighted_rolls: build.weighted_rolls,
                overall_gap_to_target: (target_score - build.normalized_score).max(0.0),
                slots,
                weakest_slot,
                weak_slots,
                baseline_weighted_rolls: build.baseline_weighted_rolls,
                baseline_normalized_score: build.baseline_normalized_score,
                delta_weighted_rolls: build.delta_weighted_rolls,
                delta_normalized_score: build.delta_normalized_score,
                borrowed_owners: build.borrowed_owners.clone(),
            }
        }
        DemandOutcome::Infeasible { reason } => unsolved_completion(
            solution,
            purpose,
            target_score,
            CompletionStatus::Infeasible {
                reason: reason.clone(),
            },
        ),
        DemandOutcome::Cancelled => {
            unsolved_completion(solution, purpose, target_score, CompletionStatus::Cancelled)
        }
    }
}

fn zero_slots(target_score: f64) -> Vec<SlotCompletion> {
    SlotKey::ALL
        .iter()
        .map(|slot| SlotCompletion {
            slot: *slot,
            artifact_id: None,
            set_key: None,
            main_stat: None,
            rarity: None,
            level: None,
            borrowed_from: None,
            weighted_rolls: 0.0,
            normalized_score: 0.0,
            target_score,
            gap_to_target: target_score.max(0.0),
            weak: false,
        })
        .collect()
}

fn unsolved_completion(
    solution: &crate::optimizer::DemandSolution,
    purpose: &str,
    target_score: f64,
    status: CompletionStatus,
) -> CharacterCompletion {
    CharacterCompletion {
        target_id: solution.target_id.clone(),
        character_key: solution.character_key.clone(),
        purpose: purpose.to_owned(),
        priority: solution.priority,
        status,
        overall_completion: 0.0,
        overall_weighted_rolls: 0.0,
        overall_gap_to_target: target_score.max(0.0),
        slots: zero_slots(target_score),
        weakest_slot: None,
        weak_slots: Vec::new(),
        baseline_weighted_rolls: 0.0,
        baseline_normalized_score: 0.0,
        delta_weighted_rolls: 0.0,
        delta_normalized_score: 0.0,
        borrowed_owners: Vec::new(),
    }
}

#[cfg(test)]
mod tests;
