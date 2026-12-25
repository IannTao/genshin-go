//! Multi-demand artifact loadout optimization with branch-and-bound search.
//!
//! The optimizer consumes immutable [`Artifact`] snapshots and one
//! [`BuildTarget`] per simultaneous demand. Two orthogonal policies control
//! candidate eligibility and allocation:
//!
//! - [`EquipmentPolicy::Borrow`] may use any equipped artifact while reporting
//!   the source character on every borrowed assignment and honoring
//!   [`OptimizationRequest::reserved_ids`].
//! - [`EquipmentPolicy::Protected`] only uses idle artifacts plus the demand
//!   character's own equipped artifacts; artifacts with an unknown or foreign
//!   owner are never treated as idle.
//! - [`AllocationPolicy::Priority`] allocates demands in ascending target
//!   priority order, blocking higher-priority occupied instances only for
//!   demands that are mutually exclusive with them.
//! - [`AllocationPolicy::Independent`] solves every demand independently and
//!   reports every pair of mutually exclusive demands that share an artifact.
//!
//! [`OptimizationScenario`] declares simultaneous-use groups. Conflict is not
//! transitive: if A shares a scenario with B and B shares a different scenario
//! with C, A and C may still share the same artifact. Demands that participate
//! in scenarios only conflict when they co-occur; pairs involving a demand not
//! covered by any scenario fall back to the default rule (different characters
//! cannot share, different purposes of the same character may swap).
//!
//! Each single-demand solve uses a deterministic branch-and-bound search:
//! candidates are filtered by accepted main stats, ownership, reserved and
//! blocked instances, sorted by single-artifact value, then bounded to a
//! high-quality frontier per slot and relevant set. Upper-bound tables honor
//! the set constraint and optional energy-recharge floor, a greedy warm start
//! seeds a near-optimal incumbent, and optional progress callbacks plus a
//! cooperative [`CancellationToken`] support background execution.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use genshin_data::keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey};
use serde::{Deserialize, Serialize};

use crate::{
    builds::{BuildTarget, SetConstraint},
    config::{AllocationPolicy, EquipmentPolicy, ScenarioPolicy},
    error::EngineError,
    model::{Artifact, ArtifactId},
    scoring::{FULL_SUBSTAT_ROLLS, MAIN_STAT_SCORE_SHARE, SUBSTAT_SCORE_SHARE, ScoringEngine},
};

const SLOT_COUNT: usize = 5;
const EPSILON: f64 = 1e-9;
const MAX_FOUR_NEED: usize = 5;
const MAX_TWO_NEED: usize = 2;

/// Search objective for one optimization request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OptimizationObjective {
    /// Sum of weighted effective substat rolls across the five slots.
    #[default]
    WeightedRolls,
    /// Average of per-slot normalized main-plus-substat scores in `0..=100`.
    NormalizedScore,
}

/// One simultaneous-use scenario referencing demand target identities.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizationScenario {
    /// Stable scenario identity unique within one request.
    pub scenario_id: String,
    /// Target identities sharing this scenario; none may share an artifact in
    /// an exclusive allocation.
    pub demand_ids: Vec<String>,
}

/// Complete multi-demand optimization input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizationRequest {
    /// Demands to solve; each target identity must be unique.
    pub demands: Vec<BuildTarget>,
    /// Optional simultaneous-use groups; empty uses the default conflict rule.
    #[serde(default)]
    pub scenarios: Vec<OptimizationScenario>,
    /// Borrow and allocation strategy.
    #[serde(default)]
    pub policy: ScenarioPolicy,
    /// Objective maximized for every demand.
    #[serde(default)]
    pub objective: OptimizationObjective,
    /// Artifact instances reserved for other uses and excluded from every demand.
    #[serde(default)]
    pub reserved_ids: BTreeSet<ArtifactId>,
}

/// Bounds controlling candidate cropping and progress callback frequency.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OptimizerConfig {
    /// Maximum scored candidates kept per slot and per relevant set category.
    pub max_candidates_per_slot: usize,
    /// Emit a searching progress callback after this many visited nodes.
    pub progress_interval_nodes: u64,
}

impl Default for OptimizerConfig {
    fn default() -> Self {
        Self {
            max_candidates_per_slot: 24,
            progress_interval_nodes: 1024,
        }
    }
}

/// Cooperative cancellation token checked by the optimizer.
pub trait CancellationToken {
    /// Returns whether the ongoing solve should stop.
    fn is_cancelled(&self) -> bool;
}

impl CancellationToken for AtomicBool {
    fn is_cancelled(&self) -> bool {
        self.load(Ordering::Relaxed)
    }
}

impl CancellationToken for Arc<AtomicBool> {
    fn is_cancelled(&self) -> bool {
        self.load(Ordering::Relaxed)
    }
}

/// Progress phase reported through the optional callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProgressPhase {
    /// One demand started preparing candidates and searching.
    DemandStarted,
    /// The branch-and-bound search visited another progress interval.
    Searching,
    /// One demand produced a solved, infeasible, or cancelled outcome.
    DemandFinished,
    /// Every demand in the request finished.
    Finished,
}

/// Progress snapshot passed to the optional callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizationProgress {
    /// Current phase.
    pub phase: ProgressPhase,
    /// Zero-based position in priority solve order.
    pub demand_index: usize,
    /// Total number of demands in the request.
    pub demand_count: usize,
    /// Demands whose outcome is already decided.
    pub completed_demands: usize,
    /// Branch-and-bound nodes visited so far across the request.
    pub nodes_explored: u64,
    /// Complete combinations scored so far, including warm-start trials.
    pub combinations_evaluated: u64,
}

/// Cancellation token and progress callback for one solve call.
pub struct SolveControl<'a> {
    cancel: Option<&'a dyn CancellationToken>,
    progress: Option<&'a dyn Fn(OptimizationProgress)>,
}

impl<'a> SolveControl<'a> {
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

    /// Attaches a progress callback invoked from the solving thread.
    #[must_use]
    pub fn with_progress(mut self, callback: &'a dyn Fn(OptimizationProgress)) -> Self {
        self.progress = Some(callback);
        self
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.is_some_and(CancellationToken::is_cancelled)
    }

    fn emit(&self, progress: OptimizationProgress) {
        if let Some(callback) = self.progress {
            callback(progress);
        }
    }
}

impl Default for SolveControl<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// One artifact bound to its slot in a solved build.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotAssignment {
    /// Artifact slot.
    pub slot: SlotKey,
    /// Artifact content identity.
    pub artifact_id: ArtifactId,
    /// Artifact set key.
    pub set_key: ArtifactSetKey,
    /// Artifact rarity.
    pub rarity: u8,
    /// Artifact enhancement level.
    pub level: u8,
    /// Accepted main stat.
    pub main_stat: StatKey,
    /// Character currently owning the artifact when borrowed from another character.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub borrowed_from: Option<CharacterKey>,
    /// Accepted main weight divided by the slot's best accepted weight.
    pub main_stat_match: f64,
    /// Weighted effective substat rolls counted after the combined crit-rate cap.
    pub weighted_rolls: f64,
    /// Normalized main-plus-substat score counted after the combined crit-rate cap.
    pub normalized_score: f64,
}

/// Complete five-slot score and baseline comparison for one solved demand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizedBuild {
    /// Exactly five assignments ordered by slot.
    pub assignments: Vec<SlotAssignment>,
    /// Combined weighted effective substat rolls after crit-rate capping.
    pub weighted_rolls: f64,
    /// Average of five slot normalized scores in `0..=100`.
    pub normalized_score: f64,
    /// Combined artifact-layer crit rate before capping.
    pub crit_rate_total: f64,
    /// Combined artifact-layer crit rate counted after capping.
    pub crit_rate_counted: f64,
    /// Whether the combined crit rate exceeded the configured cap.
    pub crit_rate_capped: bool,
    /// Combined crit rate discarded by the cap.
    pub crit_rate_excess: f64,
    /// Combined artifact-layer energy recharge.
    pub energy_recharge_total: f64,
    /// Configured energy-recharge floor, when any.
    pub energy_recharge_min: Option<f64>,
    /// Shortfall below the configured energy-recharge floor.
    pub energy_recharge_shortfall: f64,
    /// Whether the combined set reaches the energy-recharge floor.
    pub meets_energy_recharge_min: bool,
    /// Number of selected artifacts per set key.
    pub set_counts: BTreeMap<ArtifactSetKey, usize>,
    /// Weighted effective rolls of the character's current equipment.
    pub baseline_weighted_rolls: f64,
    /// Normalized score of the character's current equipment.
    pub baseline_normalized_score: f64,
    /// Optimized weighted rolls minus the current-equipment baseline.
    pub delta_weighted_rolls: f64,
    /// Optimized normalized score minus the current-equipment baseline.
    pub delta_normalized_score: f64,
    /// Distinct character owners of borrowed artifacts, sorted by key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub borrowed_owners: Vec<CharacterKey>,
}

/// Explicit reason a demand has no feasible build.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum InfeasibilityReason {
    /// No eligible artifact remains for one or more slots.
    MissingSlotCandidates {
        /// Slots with an empty candidate pool after all hard filters.
        slots: Vec<SlotKey>,
    },
    /// Remaining eligible artifacts cannot satisfy the set constraint.
    SetConstraintUnsatisfiable,
    /// The maximum reachable energy recharge is below the configured floor.
    EnergyRechargeFloorUnreachable {
        /// Configured artifact-layer energy-recharge minimum.
        required: f64,
        /// Maximum artifact-layer energy recharge reachable under the set constraint.
        maximum: f64,
    },
    /// Cancellation interrupted the search before a demand finished.
    Cancelled,
}

/// Outcome of one demand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum DemandOutcome {
    /// Best feasible five-slot build found.
    Solved {
        /// Complete optimized build.
        build: OptimizedBuild,
    },
    /// No build satisfies every hard constraint.
    Infeasible {
        /// Specific infeasibility reason.
        reason: InfeasibilityReason,
    },
    /// Cancellation interrupted this demand.
    Cancelled,
}

/// One demand's result in request order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSolution {
    /// Target identity from the request.
    pub target_id: String,
    /// Demand character key.
    pub character_key: CharacterKey,
    /// Demand priority value.
    pub priority: u32,
    /// Solved build, infeasibility reason, or cancellation.
    pub outcome: DemandOutcome,
}

/// Two mutually exclusive demands sharing artifacts under independent allocation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationConflict {
    /// First target identity in request order.
    pub first_target_id: String,
    /// Second target identity in request order.
    pub second_target_id: String,
    /// Shared artifact identities ordered by identity.
    pub shared_artifact_ids: Vec<ArtifactId>,
}

/// Complete multi-demand optimization output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizationResult {
    /// Policy used for the solve.
    pub policy: ScenarioPolicy,
    /// Objective maximized for solved demands.
    pub objective: OptimizationObjective,
    /// One result per request demand in the original request order.
    pub demands: Vec<DemandSolution>,
    /// Conflicts detected under independent allocation; empty under priority.
    pub conflicts: Vec<AllocationConflict>,
    /// Whether cancellation stopped the request before all demands finished.
    pub cancelled: bool,
    /// Total branch-and-bound nodes visited.
    pub nodes_explored: u64,
    /// Total complete combinations scored.
    pub combinations_evaluated: u64,
}

/// Deterministic multi-demand artifact optimizer.
#[derive(Clone, Debug)]
pub struct ArtifactOptimizer {
    scoring: ScoringEngine,
    config: OptimizerConfig,
}

impl ArtifactOptimizer {
    /// Creates an optimizer from a precomputed scoring engine and search config.
    pub fn new(scoring: ScoringEngine, config: OptimizerConfig) -> Self {
        Self { scoring, config }
    }

    /// Creates an optimizer backed by the checked-in baseline scoring tables.
    pub fn baseline() -> Result<Self, EngineError> {
        Ok(Self::new(
            ScoringEngine::baseline()?,
            OptimizerConfig::default(),
        ))
    }

    /// Returns the scoring engine used for candidate evaluation.
    pub fn scoring(&self) -> &ScoringEngine {
        &self.scoring
    }

    /// Returns the optimizer search configuration.
    pub fn config(&self) -> &OptimizerConfig {
        &self.config
    }

    /// Solves a request without cancellation or progress reporting.
    pub fn solve(
        &self,
        inventory: &[Artifact],
        request: &OptimizationRequest,
    ) -> Result<OptimizationResult, EngineError> {
        self.solve_with_control(inventory, request, &SolveControl::new())
    }

    /// Solves a request with cancellation and progress callbacks.
    #[expect(
        clippy::too_many_lines,
        reason = "one orchestration keeps conflict building, priority blocking, cancellation, and result projection together"
    )]
    pub fn solve_with_control(
        &self,
        inventory: &[Artifact],
        request: &OptimizationRequest,
        control: &SolveControl<'_>,
    ) -> Result<OptimizationResult, EngineError> {
        validate_request(request)?;
        if self.config.max_candidates_per_slot == 0 {
            return Err(EngineError::InvalidOptimization(
                "max_candidates_per_slot must be positive".into(),
            ));
        }
        if self.config.progress_interval_nodes == 0 {
            return Err(EngineError::InvalidOptimization(
                "progress_interval_nodes must be positive".into(),
            ));
        }
        for artifact in inventory {
            artifact.validate()?;
        }

        let demand_count = request.demands.len();
        let conflict = build_conflict_matrix(request);
        let solve_order = priority_order(&request.demands);
        let mut context = RunContext {
            control,
            config: &self.config,
            total_nodes: 0,
            total_combinations: 0,
            completed_demands: 0,
            next_progress_node: self.config.progress_interval_nodes,
        };
        let mut outcomes: Vec<Option<DemandOutcome>> = vec![None; demand_count];
        let mut assigned: Vec<Option<Vec<ArtifactId>>> = vec![None; demand_count];
        let mut cancelled = false;

        for (position, &demand_index) in solve_order.iter().enumerate() {
            if context.is_cancelled() {
                cancelled = true;
                break;
            }
            context.emit(OptimizationProgress {
                phase: ProgressPhase::DemandStarted,
                demand_index: position,
                demand_count,
                completed_demands: context.completed_demands,
                nodes_explored: context.total_nodes,
                combinations_evaluated: context.total_combinations,
            });
            if context.is_cancelled() {
                cancelled = true;
                break;
            }

            let mut blocked = request.reserved_ids.clone();
            if request.policy.allocation == AllocationPolicy::Priority {
                for (previous_index, previous_assignment) in assigned.iter().enumerate() {
                    if !conflict[demand_index][previous_index] {
                        continue;
                    }
                    if let Some(ids) = previous_assignment {
                        blocked.extend(ids.iter().cloned());
                    }
                }
            }

            let outcome = self.solve_demand(
                inventory,
                request,
                demand_index,
                &blocked,
                &mut context,
                position,
            )?;
            if matches!(outcome, DemandOutcome::Cancelled) {
                outcomes[demand_index] = Some(DemandOutcome::Cancelled);
                cancelled = true;
                break;
            }
            if let DemandOutcome::Solved { build } = &outcome {
                assigned[demand_index] = Some(
                    build
                        .assignments
                        .iter()
                        .map(|assignment| assignment.artifact_id.clone())
                        .collect(),
                );
            }
            outcomes[demand_index] = Some(outcome);
            context.completed_demands += 1;
            context.emit(OptimizationProgress {
                phase: ProgressPhase::DemandFinished,
                demand_index: position,
                demand_count,
                completed_demands: context.completed_demands,
                nodes_explored: context.total_nodes,
                combinations_evaluated: context.total_combinations,
            });
        }

        let mut demands = Vec::with_capacity(demand_count);
        for (index, target) in request.demands.iter().enumerate() {
            let outcome = outcomes
                .get_mut(index)
                .and_then(Option::take)
                .unwrap_or(DemandOutcome::Cancelled);
            demands.push(DemandSolution {
                target_id: target.target_id.clone(),
                character_key: target.character_key.clone(),
                priority: target.priority,
                outcome,
            });
        }

        if !cancelled {
            context.emit(OptimizationProgress {
                phase: ProgressPhase::Finished,
                demand_index: demand_count.saturating_sub(1),
                demand_count,
                completed_demands: context.completed_demands,
                nodes_explored: context.total_nodes,
                combinations_evaluated: context.total_combinations,
            });
        }

        let conflicts = if request.policy.allocation == AllocationPolicy::Independent {
            collect_independent_conflicts(request, &conflict, &demands)
        } else {
            Vec::new()
        };

        Ok(OptimizationResult {
            policy: request.policy,
            objective: request.objective,
            demands,
            conflicts,
            cancelled,
            nodes_explored: context.total_nodes,
            combinations_evaluated: context.total_combinations,
        })
    }

    fn solve_demand(
        &self,
        inventory: &[Artifact],
        request: &OptimizationRequest,
        demand_index: usize,
        blocked: &BTreeSet<ArtifactId>,
        context: &mut RunContext<'_, '_>,
        position: usize,
    ) -> Result<DemandOutcome, EngineError> {
        let target = &request.demands[demand_index];
        let Some(mut candidates) =
            self.prepare_candidates(inventory, target, request, blocked, context)?
        else {
            return Ok(DemandOutcome::Cancelled);
        };

        let mut missing_slots = Vec::new();
        for slot in SlotKey::ALL {
            if candidates[slot_index(*slot)].is_empty() {
                missing_slots.push(*slot);
            }
        }
        if !missing_slots.is_empty() {
            return Ok(DemandOutcome::Infeasible {
                reason: InfeasibilityReason::MissingSlotCandidates {
                    slots: missing_slots,
                },
            });
        }

        let max_per_slot = self.config.max_candidates_per_slot;
        for slot_candidates in &mut candidates {
            crop_candidates(slot_candidates, max_per_slot, &target.set_constraint);
        }

        let mut order = [0_usize, 1, 2, 3, 4];
        order.sort_by_key(|&index| (candidates[index].len(), index));
        let slices: [&[Candidate]; SLOT_COUNT] =
            std::array::from_fn(|position_index| candidates[order[position_index]].as_slice());

        let tables = build_bound_tables(
            &slices,
            &target.set_constraint,
            target.energy_recharge_min.is_some(),
        );

        let initial_needs = match &target.set_constraint {
            SetConstraint::Any => (0_u8, 0_u8),
            SetConstraint::FourPiece { .. } => (4, 0),
            SetConstraint::TwoPlusTwo { .. } => (2, 2),
        };
        let (set_ub, set_er) =
            tables.lookup(0, &target.set_constraint, initial_needs.0, initial_needs.1);
        if set_ub.is_none() {
            return Ok(DemandOutcome::Infeasible {
                reason: InfeasibilityReason::SetConstraintUnsatisfiable,
            });
        }
        if let Some(required) = target.energy_recharge_min {
            let Some(maximum) = set_er else {
                return Ok(DemandOutcome::Infeasible {
                    reason: InfeasibilityReason::SetConstraintUnsatisfiable,
                });
            };
            if maximum + EPSILON < required {
                return Ok(DemandOutcome::Infeasible {
                    reason: InfeasibilityReason::EnergyRechargeFloorUnreachable {
                        required,
                        maximum,
                    },
                });
            }
        }

        let (cancelled, best_selection, order) = {
            let mut search = DemandSearch {
                target,
                objective: request.objective,
                constraint: &target.set_constraint,
                slices,
                order,
                tables,
                best_indices: std::array::from_fn(|position_index| {
                    best_category_indices(slices[position_index], &target.set_constraint)
                }),
                chosen: [0; SLOT_COUNT],
                best: None,
                best_value: f64::NEG_INFINITY,
                context,
                demand_position: position,
                demand_count: request.demands.len(),
            };
            let cancelled = search.run();
            (cancelled, search.best, search.order)
        };
        if cancelled {
            return Ok(DemandOutcome::Cancelled);
        }
        let Some(best_selection) = best_selection else {
            return Ok(DemandOutcome::Infeasible {
                reason: InfeasibilityReason::SetConstraintUnsatisfiable,
            });
        };

        let baseline = self.baseline_scores(inventory, target)?;
        let build = build_solved_build(&order, &candidates, &best_selection, target, baseline);
        Ok(DemandOutcome::Solved { build })
    }

    fn prepare_candidates(
        &self,
        inventory: &[Artifact],
        target: &BuildTarget,
        request: &OptimizationRequest,
        blocked: &BTreeSet<ArtifactId>,
        context: &RunContext<'_, '_>,
    ) -> Result<Option<[Vec<Candidate>; SLOT_COUNT]>, EngineError> {
        let mut uncapped_target = target.clone();
        uncapped_target.crit_rate_cap = None;
        uncapped_target.energy_recharge_min = None;
        let mut candidates: [Vec<Candidate>; SLOT_COUNT] = std::array::from_fn(|_| Vec::new());
        let mut visited = 0_u32;
        for artifact in inventory {
            if visited.is_multiple_of(256) && context.is_cancelled() {
                return Ok(None);
            }
            visited = visited.saturating_add(1);

            if request.reserved_ids.contains(&artifact.id) || blocked.contains(&artifact.id) {
                continue;
            }
            let borrowable = match request.policy.equipment {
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

            let score = self.scoring.score_artifact(artifact, &uncapped_target)?;
            let mut non_crit_weighted = 0.0;
            let mut crit_weighted = 0.0;
            for contribution in &score.contributions {
                if contribution.stat == StatKey::CritRate {
                    crit_weighted += contribution.weighted_rolls;
                } else {
                    non_crit_weighted += contribution.weighted_rolls;
                }
            }
            let item_value = match request.objective {
                OptimizationObjective::WeightedRolls => non_crit_weighted + crit_weighted,
                OptimizationObjective::NormalizedScore => score.normalized_score,
            };
            let borrowed_from = match request.policy.equipment {
                EquipmentPolicy::Borrow => artifact
                    .location
                    .as_ref()
                    .filter(|owner| *owner != &target.character_key)
                    .cloned(),
                EquipmentPolicy::Protected => None,
            };
            let candidate = Candidate {
                artifact_id: artifact.id.clone(),
                slot: artifact.slot,
                set_key: artifact.set_key.clone(),
                rarity: artifact.rarity,
                level: artifact.level,
                main_stat: artifact.main_stat,
                borrowed_from,
                main_stat_match: score.main_stat_match,
                non_crit_weighted,
                crit_weighted,
                crit_rate_total: score.crit_rate_total,
                energy_recharge_total: score.energy_recharge_total,
                item_value,
            };
            candidates[slot_index(artifact.slot)].push(candidate);
        }
        for slot_candidates in &mut candidates {
            slot_candidates.sort_by(|left, right| {
                right
                    .item_value
                    .total_cmp(&left.item_value)
                    .then_with(|| left.artifact_id.cmp(&right.artifact_id))
            });
        }
        Ok(Some(candidates))
    }

    fn baseline_scores(
        &self,
        inventory: &[Artifact],
        target: &BuildTarget,
    ) -> Result<(f64, f64), EngineError> {
        let mut equipped: [Option<&Artifact>; SLOT_COUNT] = [None; SLOT_COUNT];
        for artifact in inventory {
            if artifact.location.as_ref() != Some(&target.character_key) {
                continue;
            }
            let index = slot_index(artifact.slot);
            if equipped[index].is_none() {
                equipped[index] = Some(artifact);
            }
        }
        if equipped.iter().all(Option::is_none) {
            return Ok((0.0, 0.0));
        }
        let mut uncapped_target = target.clone();
        uncapped_target.crit_rate_cap = None;
        uncapped_target.energy_recharge_min = None;
        let mut parts = Vec::new();
        for artifact in equipped.into_iter().flatten() {
            let score = self.scoring.score_artifact(artifact, &uncapped_target)?;
            let mut non_crit = 0.0;
            let mut crit = 0.0;
            for contribution in &score.contributions {
                if contribution.stat == StatKey::CritRate {
                    crit += contribution.weighted_rolls;
                } else {
                    non_crit += contribution.weighted_rolls;
                }
            }
            parts.push((score.main_stat_match, non_crit, crit, score.crit_rate_total));
        }
        let total_crit: f64 = parts.iter().map(|part| part.3).sum();
        let scale = crit_scale(target.crit_rate_cap, total_crit);
        let mut weighted = 0.0;
        let mut normalized_sum = 0.0;
        for (main_match, non_crit, crit, _) in parts {
            let slot_weighted = non_crit + crit * scale;
            weighted += slot_weighted;
            normalized_sum += slot_normalized_score(main_match, slot_weighted);
        }
        Ok((weighted, normalized_sum / 5.0))
    }
}

fn validate_request(request: &OptimizationRequest) -> Result<(), EngineError> {
    request.policy.validate()?;
    let mut demand_ids = BTreeSet::new();
    for target in &request.demands {
        target.validate()?;
        if !demand_ids.insert(target.target_id.as_str()) {
            return Err(EngineError::InvalidOptimization(format!(
                "duplicate demand target `{}`",
                target.target_id
            )));
        }
    }
    let mut scenario_ids = BTreeSet::new();
    for scenario in &request.scenarios {
        if scenario.scenario_id.trim().is_empty() {
            return Err(EngineError::InvalidOptimization(
                "scenario_id must not be empty".into(),
            ));
        }
        if !scenario_ids.insert(scenario.scenario_id.as_str()) {
            return Err(EngineError::InvalidOptimization(format!(
                "duplicate scenario `{}`",
                scenario.scenario_id
            )));
        }
        if scenario.demand_ids.is_empty() {
            return Err(EngineError::InvalidOptimization(format!(
                "scenario `{}` must reference at least one demand",
                scenario.scenario_id
            )));
        }
        let mut members = BTreeSet::new();
        for demand_id in &scenario.demand_ids {
            if !demand_ids.contains(demand_id.as_str()) {
                return Err(EngineError::InvalidOptimization(format!(
                    "scenario `{}` references unknown demand `{demand_id}`",
                    scenario.scenario_id
                )));
            }
            if !members.insert(demand_id.as_str()) {
                return Err(EngineError::InvalidOptimization(format!(
                    "scenario `{}` repeats demand `{demand_id}`",
                    scenario.scenario_id
                )));
            }
        }
    }
    Ok(())
}

fn priority_order(demands: &[BuildTarget]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..demands.len()).collect();
    order.sort_by(|&left, &right| {
        demands[left]
            .priority
            .cmp(&demands[right].priority)
            .then_with(|| demands[left].target_id.cmp(&demands[right].target_id))
    });
    order
}

fn build_conflict_matrix(request: &OptimizationRequest) -> Vec<Vec<bool>> {
    let count = request.demands.len();
    let mut conflict = vec![vec![false; count]; count];
    let demand_index: BTreeMap<&str, usize> = request
        .demands
        .iter()
        .enumerate()
        .map(|(index, target)| (target.target_id.as_str(), index))
        .collect();
    let mut covered = vec![false; count];
    for scenario in &request.scenarios {
        let members: Vec<usize> = scenario
            .demand_ids
            .iter()
            .filter_map(|id| demand_index.get(id.as_str()).copied())
            .collect();
        for member in &members {
            covered[*member] = true;
        }
        for (left_position, &left) in members.iter().enumerate() {
            for &right in &members[left_position + 1..] {
                if let Some(row) = conflict.get_mut(left)
                    && let Some(cell) = row.get_mut(right)
                {
                    *cell = true;
                }
                if let Some(row) = conflict.get_mut(right)
                    && let Some(cell) = row.get_mut(left)
                {
                    *cell = true;
                }
            }
        }
    }
    for left in 0..count {
        for right in left + 1..count {
            if conflict[left][right] {
                continue;
            }
            let both_covered = covered[left] && covered[right];
            let same_character =
                request.demands[left].character_key == request.demands[right].character_key;
            if !both_covered && !same_character {
                conflict[left][right] = true;
                conflict[right][left] = true;
            }
        }
    }
    conflict
}

fn collect_independent_conflicts(
    request: &OptimizationRequest,
    conflict: &[Vec<bool>],
    solutions: &[DemandSolution],
) -> Vec<AllocationConflict> {
    let assigned: Vec<Option<BTreeSet<&ArtifactId>>> = solutions
        .iter()
        .map(|solution| match &solution.outcome {
            DemandOutcome::Solved { build } => Some(
                build
                    .assignments
                    .iter()
                    .map(|assignment| &assignment.artifact_id)
                    .collect(),
            ),
            DemandOutcome::Infeasible { .. } | DemandOutcome::Cancelled => None,
        })
        .collect();
    let mut conflicts = Vec::new();
    for left in 0..request.demands.len() {
        for right in left + 1..request.demands.len() {
            if !conflict[left][right] {
                continue;
            }
            let (Some(left_ids), Some(right_ids)) = (&assigned[left], &assigned[right]) else {
                continue;
            };
            let shared: BTreeSet<ArtifactId> = left_ids
                .intersection(right_ids)
                .map(|id| (*id).clone())
                .collect();
            if shared.is_empty() {
                continue;
            }
            conflicts.push(AllocationConflict {
                first_target_id: request.demands[left].target_id.clone(),
                second_target_id: request.demands[right].target_id.clone(),
                shared_artifact_ids: shared.into_iter().collect(),
            });
        }
    }
    conflicts
}

#[derive(Clone, Debug)]
struct Candidate {
    artifact_id: ArtifactId,
    slot: SlotKey,
    set_key: ArtifactSetKey,
    rarity: u8,
    level: u8,
    main_stat: StatKey,
    borrowed_from: Option<CharacterKey>,
    main_stat_match: f64,
    non_crit_weighted: f64,
    crit_weighted: f64,
    crit_rate_total: f64,
    energy_recharge_total: f64,
    item_value: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct SlotBounds {
    any_value: Option<f64>,
    first_value: Option<f64>,
    second_value: Option<f64>,
    any_er: Option<f64>,
    first_er: Option<f64>,
    second_er: Option<f64>,
}

const ER_LAMBDAS: [f64; 12] = [
    0.01, 0.025, 0.05, 0.075, 0.1, 0.13, 0.16, 0.2, 0.3, 0.5, 0.8, 1.4,
];

#[derive(Clone, Copy, Debug, Default)]
struct ValueSuffix {
    any: [Option<f64>; SLOT_COUNT + 1],
    four: [[Option<f64>; MAX_FOUR_NEED + 1]; SLOT_COUNT + 1],
    two: [[[Option<f64>; MAX_TWO_NEED + 1]; MAX_TWO_NEED + 1]; SLOT_COUNT + 1],
}

impl ValueSuffix {
    fn build(bounds: &[SlotBounds; SLOT_COUNT], constraint: &SetConstraint) -> Self {
        let mut tables = Self::default();
        tables.any[SLOT_COUNT] = Some(0.0);
        tables.four[SLOT_COUNT][0] = Some(0.0);
        tables.two[SLOT_COUNT][0][0] = Some(0.0);
        for depth in (0..SLOT_COUNT).rev() {
            let slot_bounds = bounds[depth];
            tables.any[depth] = add_optional(tables.any[depth + 1], slot_bounds.any_value);

            if matches!(constraint, SetConstraint::FourPiece { .. }) {
                for need in 0..=MAX_FOUR_NEED {
                    let mut value =
                        add_optional(tables.four[depth + 1][need], slot_bounds.any_value);
                    if need > 0 {
                        value = max_optional(
                            value,
                            add_optional(tables.four[depth + 1][need - 1], slot_bounds.first_value),
                        );
                    }
                    tables.four[depth][need] = value;
                }
            }

            if matches!(constraint, SetConstraint::TwoPlusTwo { .. }) {
                for need_first in 0..=MAX_TWO_NEED {
                    for need_second in 0..=MAX_TWO_NEED {
                        let mut value = add_optional(
                            tables.two[depth + 1][need_first][need_second],
                            slot_bounds.any_value,
                        );
                        value = max_optional(
                            value,
                            add_optional(
                                tables.two[depth + 1][need_first.saturating_sub(1)][need_second],
                                slot_bounds.first_value,
                            ),
                        );
                        value = max_optional(
                            value,
                            add_optional(
                                tables.two[depth + 1][need_first][need_second.saturating_sub(1)],
                                slot_bounds.second_value,
                            ),
                        );
                        tables.two[depth][need_first][need_second] = value;
                    }
                }
            }
        }
        tables
    }

    fn lookup(
        &self,
        depth: usize,
        constraint: &SetConstraint,
        need_first: u8,
        need_second: u8,
    ) -> Option<f64> {
        match constraint {
            SetConstraint::Any => self.any[depth],
            SetConstraint::FourPiece { .. } => {
                let need = usize::from(need_first).min(MAX_FOUR_NEED);
                self.four[depth][need]
            }
            SetConstraint::TwoPlusTwo { .. } => {
                let first = usize::from(need_first).min(MAX_TWO_NEED);
                let second = usize::from(need_second).min(MAX_TWO_NEED);
                self.two[depth][first][second]
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
struct BoundTables {
    values: ValueSuffix,
    energy_recharge: ValueSuffix,
    lagrange: [ValueSuffix; ER_LAMBDAS.len()],
}

impl BoundTables {
    fn lookup(
        &self,
        depth: usize,
        constraint: &SetConstraint,
        need_first: u8,
        need_second: u8,
    ) -> (Option<f64>, Option<f64>) {
        (
            self.values
                .lookup(depth, constraint, need_first, need_second),
            self.energy_recharge
                .lookup(depth, constraint, need_first, need_second),
        )
    }

    fn lagrangian_upper_bound(
        &self,
        depth: usize,
        constraint: &SetConstraint,
        need_first: u8,
        need_second: u8,
        current_value: f64,
        need_er: f64,
    ) -> Option<f64> {
        let mut upper = None;
        for (index, lambda) in ER_LAMBDAS.iter().enumerate() {
            let suffix = self.lagrange[index].lookup(depth, constraint, need_first, need_second)?;
            let bound = current_value + suffix - lambda * need_er;
            upper = Some(match upper {
                Some(current) => f64::min(current, bound),
                None => bound,
            });
        }
        upper
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SetCategory {
    Any,
    First,
    Second,
}

fn category_matches(
    candidate: &Candidate,
    category: SetCategory,
    constraint: &SetConstraint,
) -> bool {
    match category {
        SetCategory::Any => true,
        SetCategory::First => match constraint {
            SetConstraint::Any => false,
            SetConstraint::FourPiece { set_key } => &candidate.set_key == set_key,
            SetConstraint::TwoPlusTwo { first, .. } => &candidate.set_key == first,
        },
        SetCategory::Second => match constraint {
            SetConstraint::TwoPlusTwo { second, .. } => &candidate.set_key == second,
            SetConstraint::Any | SetConstraint::FourPiece { .. } => false,
        },
    }
}

fn slot_bounds(candidates: &[Candidate], constraint: &SetConstraint) -> SlotBounds {
    slot_bounds_with(candidates, constraint, |candidate| candidate.item_value)
}

fn slot_bounds_with(
    candidates: &[Candidate],
    constraint: &SetConstraint,
    value_of: impl Fn(&Candidate) -> f64,
) -> SlotBounds {
    let mut bounds = SlotBounds::default();
    for candidate in candidates {
        let candidate_value = value_of(candidate);
        let update_value = |slot: &mut Option<f64>| {
            *slot = Some(match *slot {
                Some(current) => current.max(candidate_value),
                None => candidate_value,
            });
        };
        let update_er = |slot: &mut Option<f64>| {
            *slot = Some(match *slot {
                Some(current) => current.max(candidate.energy_recharge_total),
                None => candidate.energy_recharge_total,
            });
        };
        update_value(&mut bounds.any_value);
        update_er(&mut bounds.any_er);
        if category_matches(candidate, SetCategory::First, constraint) {
            update_value(&mut bounds.first_value);
            update_er(&mut bounds.first_er);
        }
        if category_matches(candidate, SetCategory::Second, constraint) {
            update_value(&mut bounds.second_value);
            update_er(&mut bounds.second_er);
        }
    }
    bounds
}

fn add_optional(base: Option<f64>, addition: Option<f64>) -> Option<f64> {
    match (base, addition) {
        (Some(left), Some(right)) => Some(left + right),
        _ => None,
    }
}

fn max_optional(current: Option<f64>, candidate: Option<f64>) -> Option<f64> {
    match (current, candidate) {
        (Some(left), Some(right)) => Some(left.max(right)),
        (Some(existing), None) | (None, Some(existing)) => Some(existing),
        (None, None) => None,
    }
}

fn build_bound_tables(
    slices: &[&[Candidate]; SLOT_COUNT],
    constraint: &SetConstraint,
    with_lagrange: bool,
) -> BoundTables {
    let bounds: [SlotBounds; SLOT_COUNT] =
        std::array::from_fn(|position| slot_bounds(slices[position], constraint));
    let er_bounds: [SlotBounds; SLOT_COUNT] = std::array::from_fn(|position| {
        let source = bounds[position];
        SlotBounds {
            any_value: source.any_er,
            first_value: source.first_er,
            second_value: source.second_er,
            ..SlotBounds::default()
        }
    });
    let mut tables = BoundTables {
        values: ValueSuffix::build(&bounds, constraint),
        energy_recharge: ValueSuffix::build(&er_bounds, constraint),
        lagrange: std::array::from_fn(|_| ValueSuffix::default()),
    };
    if with_lagrange {
        for (index, lambda) in ER_LAMBDAS.iter().enumerate() {
            let lambda_bounds: [SlotBounds; SLOT_COUNT] = std::array::from_fn(|position| {
                slot_bounds_with(slices[position], constraint, |candidate| {
                    candidate.item_value + lambda * candidate.energy_recharge_total
                })
            });
            tables.lagrange[index] = ValueSuffix::build(&lambda_bounds, constraint);
        }
    }
    tables
}

fn crop_candidates(candidates: &mut Vec<Candidate>, limit: usize, constraint: &SetConstraint) {
    if candidates.len() <= limit {
        return;
    }
    let relevant_sets: Vec<&ArtifactSetKey> = match constraint {
        SetConstraint::Any => Vec::new(),
        SetConstraint::FourPiece { set_key } => vec![set_key],
        SetConstraint::TwoPlusTwo { first, second } => vec![first, second],
    };
    let mut keep = vec![false; candidates.len()];
    for flag in keep.iter_mut().take(limit) {
        *flag = true;
    }
    for set_key in &relevant_sets {
        let mut kept = 0_usize;
        for (index, candidate) in candidates.iter().enumerate() {
            if &candidate.set_key != *set_key {
                continue;
            }
            if kept >= limit {
                break;
            }
            if let Some(flag) = keep.get_mut(index) {
                *flag = true;
            }
            kept += 1;
        }
    }
    let mut keep_max_er = |filter: &dyn Fn(&Candidate) -> bool| {
        let mut best: Option<(usize, f64)> = None;
        for (index, candidate) in candidates.iter().enumerate() {
            if !filter(candidate) {
                continue;
            }
            if best.is_none_or(|(_, value)| candidate.energy_recharge_total > value) {
                best = Some((index, candidate.energy_recharge_total));
            }
        }
        if let Some((index, _)) = best
            && let Some(flag) = keep.get_mut(index)
        {
            *flag = true;
        }
    };
    keep_max_er(&|_| true);
    for set_key in &relevant_sets {
        keep_max_er(&|candidate| &candidate.set_key == *set_key);
    }
    let mut kept_candidates = Vec::with_capacity(limit.saturating_mul(3));
    for (index, candidate) in candidates.drain(..).enumerate() {
        if keep.get(index).copied().unwrap_or(false) {
            kept_candidates.push(candidate);
        }
    }
    *candidates = kept_candidates;
}

#[derive(Clone, Copy, Debug, Default)]
struct BestCategoryIndices {
    any: Option<usize>,
    first: Option<usize>,
    second: Option<usize>,
}

fn best_category_indices(
    candidates: &[Candidate],
    constraint: &SetConstraint,
) -> BestCategoryIndices {
    let mut indices = BestCategoryIndices {
        any: if candidates.is_empty() { None } else { Some(0) },
        first: None,
        second: None,
    };
    for (index, candidate) in candidates.iter().enumerate() {
        if indices.first.is_none() && category_matches(candidate, SetCategory::First, constraint) {
            indices.first = Some(index);
        }
        if indices.second.is_none() && category_matches(candidate, SetCategory::Second, constraint)
        {
            indices.second = Some(index);
        }
        if indices.first.is_some() && indices.second.is_some() {
            break;
        }
    }
    indices
}

fn candidate_category_index(indices: &BestCategoryIndices, category: SetCategory) -> Option<usize> {
    match category {
        SetCategory::Any => indices.any,
        SetCategory::First => indices.first,
        SetCategory::Second => indices.second,
    }
}

struct RunContext<'c, 't> {
    control: &'c SolveControl<'t>,
    config: &'c OptimizerConfig,
    total_nodes: u64,
    total_combinations: u64,
    completed_demands: usize,
    next_progress_node: u64,
}

impl RunContext<'_, '_> {
    fn is_cancelled(&self) -> bool {
        self.control.is_cancelled()
    }

    fn emit(&self, progress: OptimizationProgress) {
        self.control.emit(progress);
    }

    fn record_node(&mut self, demand_position: usize, demand_count: usize) -> bool {
        if self.is_cancelled() {
            return true;
        }
        self.total_nodes = self.total_nodes.saturating_add(1);
        if self.total_nodes >= self.next_progress_node {
            self.next_progress_node = self
                .total_nodes
                .saturating_add(self.config.progress_interval_nodes.max(1));
            self.emit(OptimizationProgress {
                phase: ProgressPhase::Searching,
                demand_index: demand_position,
                demand_count,
                completed_demands: self.completed_demands,
                nodes_explored: self.total_nodes,
                combinations_evaluated: self.total_combinations,
            });
            if self.is_cancelled() {
                return true;
            }
        }
        false
    }
}

struct SelectionMetrics {
    weighted_rolls: f64,
    normalized_sum: f64,
    meets_energy_recharge_min: bool,
}

fn selection_metrics(
    slices: &[&[Candidate]; SLOT_COUNT],
    chosen: &[usize; SLOT_COUNT],
    target: &BuildTarget,
) -> SelectionMetrics {
    let mut total_crit = 0.0;
    let mut energy_recharge_total = 0.0;
    for (position, &choice) in chosen.iter().enumerate() {
        if let Some(candidate) = slices.get(position).and_then(|slice| slice.get(choice)) {
            total_crit += candidate.crit_rate_total;
            energy_recharge_total += candidate.energy_recharge_total;
        }
    }
    let scale = crit_scale(target.crit_rate_cap, total_crit);
    let mut weighted_rolls = 0.0;
    let mut normalized_sum = 0.0;
    for (position, &choice) in chosen.iter().enumerate() {
        if let Some(candidate) = slices.get(position).and_then(|slice| slice.get(choice)) {
            let slot_weighted = candidate.non_crit_weighted + candidate.crit_weighted * scale;
            weighted_rolls += slot_weighted;
            normalized_sum += slot_normalized_score(candidate.main_stat_match, slot_weighted);
        }
    }
    let meets_energy_recharge_min = target
        .energy_recharge_min
        .is_none_or(|minimum| energy_recharge_total + EPSILON >= minimum);
    SelectionMetrics {
        weighted_rolls,
        normalized_sum,
        meets_energy_recharge_min,
    }
}

struct DemandSearch<'data, 'c, 't, 'ctx> {
    target: &'data BuildTarget,
    objective: OptimizationObjective,
    constraint: &'data SetConstraint,
    slices: [&'data [Candidate]; SLOT_COUNT],
    order: [usize; SLOT_COUNT],
    tables: BoundTables,
    best_indices: [BestCategoryIndices; SLOT_COUNT],
    chosen: [usize; SLOT_COUNT],
    best: Option<[usize; SLOT_COUNT]>,
    best_value: f64,
    context: &'ctx mut RunContext<'c, 't>,
    demand_position: usize,
    demand_count: usize,
}

impl DemandSearch<'_, '_, '_, '_> {
    fn run(&mut self) -> bool {
        self.warm_start();
        self.dfs(0, 0.0, 0.0, 0, 0)
    }

    fn structures(&self) -> Vec<[SetCategory; SLOT_COUNT]> {
        let mut structures = Vec::new();
        match self.constraint {
            SetConstraint::Any => {
                structures.push([SetCategory::Any; SLOT_COUNT]);
            }
            SetConstraint::FourPiece { .. } => {
                for off_piece in 0..SLOT_COUNT {
                    let mut structure = [SetCategory::First; SLOT_COUNT];
                    structure[off_piece] = SetCategory::Any;
                    structures.push(structure);
                }
            }
            SetConstraint::TwoPlusTwo { .. } => {
                for wildcard in 0..SLOT_COUNT {
                    let remaining: Vec<usize> =
                        (0..SLOT_COUNT).filter(|slot| *slot != wildcard).collect();
                    for first_index in 0..remaining.len() {
                        for second_index in first_index + 1..remaining.len() {
                            let mut structure = [SetCategory::Any; SLOT_COUNT];
                            for &position in &remaining {
                                structure[position] = SetCategory::Second;
                            }
                            if let Some(&position) = remaining.get(first_index) {
                                structure[position] = SetCategory::First;
                            }
                            if let Some(&position) = remaining.get(second_index) {
                                structure[position] = SetCategory::First;
                            }
                            structures.push(structure);
                        }
                    }
                }
            }
        }
        structures
    }

    #[expect(
        clippy::too_many_lines,
        reason = "warm-start structures, energy-recharge repair, and coordinate ascent keep the heuristic seed in one place"
    )]
    fn warm_start(&mut self) {
        let structures = self.structures();
        for structure in structures {
            let mut chosen = [0_usize; SLOT_COUNT];
            let mut valid = true;
            for position in 0..SLOT_COUNT {
                let Some(index) =
                    candidate_category_index(&self.best_indices[position], structure[position])
                else {
                    valid = false;
                    break;
                };
                chosen[position] = index;
            }
            if !valid {
                continue;
            }
            self.consider_selection(&chosen);
            let Some(required) = self.target.energy_recharge_min else {
                continue;
            };
            let mut total_er = self.selection_er(&chosen);
            if total_er + EPSILON >= required {
                continue;
            }

            // Iterative greedy swaps by ER gain, then coordinate ascent to
            // tighten the feasible seed before branch-and-bound.
            let mut climbed = chosen;
            let mut steps = 0_usize;
            while total_er + EPSILON < required && steps < 32 {
                steps += 1;
                let mut current_score = 0.0;
                for position in 0..SLOT_COUNT {
                    if let Some(candidate) = self.slices[position].get(climbed[position]) {
                        current_score += candidate.item_value;
                    }
                }
                let mut best_meeting: Option<(usize, usize, f64)> = None;
                let mut best_ratio: Option<(usize, usize, f64)> = None;
                for position in 0..SLOT_COUNT {
                    let Some(current) = self.slices[position].get(climbed[position]) else {
                        continue;
                    };
                    for (index, candidate) in self.slices[position].iter().enumerate() {
                        if !category_matches(candidate, structure[position], self.constraint) {
                            continue;
                        }
                        if candidate.energy_recharge_total
                            <= current.energy_recharge_total + EPSILON
                        {
                            continue;
                        }
                        let new_er = total_er - current.energy_recharge_total
                            + candidate.energy_recharge_total;
                        let new_score = current_score - current.item_value + candidate.item_value;
                        if new_er + EPSILON >= required {
                            if best_meeting.is_none_or(|(_, _, score)| new_score > score + EPSILON)
                            {
                                best_meeting = Some((position, index, new_score));
                            }
                        } else {
                            let gain = (new_er - total_er).max(EPSILON);
                            let loss = (current_score - new_score).max(-1000.0);
                            let ratio = loss / gain;
                            if best_ratio.is_none_or(|(_, _, current_ratio)| ratio < current_ratio)
                            {
                                best_ratio = Some((position, index, ratio));
                            }
                        }
                    }
                }
                let next = best_meeting
                    .map(|(position, index, _)| (position, index))
                    .or_else(|| best_ratio.map(|(position, index, _)| (position, index)));
                let Some((position, index)) = next else {
                    break;
                };
                if let (Some(previous), Some(replacement)) = (
                    self.slices[position].get(climbed[position]),
                    self.slices[position].get(index),
                ) {
                    total_er = total_er - previous.energy_recharge_total
                        + replacement.energy_recharge_total;
                }
                climbed[position] = index;
            }
            if total_er + EPSILON < required {
                continue;
            }
            // Coordinate ascent: with the other slots fixed, candidates are
            // sorted by score, so the first one meeting the ER floor is best.
            for _ in 0..SLOT_COUNT {
                let mut improved = false;
                for position in 0..SLOT_COUNT {
                    let Some(current) = self.slices[position].get(climbed[position]) else {
                        continue;
                    };
                    let base_er = total_er - current.energy_recharge_total;
                    let needed = required - base_er - EPSILON;
                    for (index, candidate) in self.slices[position].iter().enumerate() {
                        if !category_matches(candidate, structure[position], self.constraint) {
                            continue;
                        }
                        if candidate.energy_recharge_total >= needed
                            && candidate.item_value > current.item_value + EPSILON
                        {
                            total_er = base_er + candidate.energy_recharge_total;
                            climbed[position] = index;
                            improved = true;
                            break;
                        }
                    }
                }
                if !improved {
                    break;
                }
            }
            self.consider_selection(&climbed);
        }
    }

    fn selection_er(&self, chosen: &[usize; SLOT_COUNT]) -> f64 {
        let mut total = 0.0;
        for position in 0..SLOT_COUNT {
            if let Some(candidate) = self.slices[position].get(chosen[position]) {
                total += candidate.energy_recharge_total;
            }
        }
        total
    }

    fn consider_selection(&mut self, chosen: &[usize; SLOT_COUNT]) {
        self.context.total_combinations = self.context.total_combinations.saturating_add(1);
        let metrics = selection_metrics(&self.slices, chosen, self.target);
        if !metrics.meets_energy_recharge_min {
            return;
        }
        let search_value = match self.objective {
            OptimizationObjective::WeightedRolls => metrics.weighted_rolls,
            OptimizationObjective::NormalizedScore => metrics.normalized_sum,
        };
        if self.best.is_none() || search_value > self.best_value + EPSILON {
            self.best = Some(*chosen);
            self.best_value = search_value;
        }
    }

    fn dfs(
        &mut self,
        depth: usize,
        current_value: f64,
        current_er: f64,
        count_first: u8,
        count_second: u8,
    ) -> bool {
        if self
            .context
            .record_node(self.demand_position, self.demand_count)
        {
            return true;
        }
        let need_first = match self.constraint {
            SetConstraint::FourPiece { .. } => 4_u8.saturating_sub(count_first),
            SetConstraint::TwoPlusTwo { .. } => 2_u8.saturating_sub(count_first),
            SetConstraint::Any => 0,
        };
        let need_second = match self.constraint {
            SetConstraint::TwoPlusTwo { .. } => 2_u8.saturating_sub(count_second),
            SetConstraint::Any | SetConstraint::FourPiece { .. } => 0,
        };
        let (value_rest, er_rest) =
            self.tables
                .lookup(depth, self.constraint, need_first, need_second);
        let Some(value_rest) = value_rest else {
            return false;
        };
        let mut upper_bound = current_value + value_rest;
        if let Some(required) = self.target.energy_recharge_min {
            let Some(er_rest) = er_rest else {
                return false;
            };
            if current_er + er_rest + EPSILON < required {
                return false;
            }
            let need_er = (required - current_er).max(0.0);
            if need_er > EPSILON
                && let Some(lagrangian) = self.tables.lagrangian_upper_bound(
                    depth,
                    self.constraint,
                    need_first,
                    need_second,
                    current_value,
                    need_er,
                )
            {
                upper_bound = upper_bound.min(lagrangian);
            }
        }
        if self.best.is_some() && upper_bound <= self.best_value + EPSILON {
            return false;
        }
        if depth == SLOT_COUNT {
            let chosen = self.chosen;
            self.consider_selection(&chosen);
            return false;
        }

        let candidate_count = self.slices[depth].len();
        for index in 0..candidate_count {
            let (item_value, energy_recharge, next_first, next_second) = {
                let candidate = &self.slices[depth][index];
                let candidate_first =
                    category_matches(candidate, SetCategory::First, self.constraint);
                let candidate_second =
                    category_matches(candidate, SetCategory::Second, self.constraint);
                let (first, second) = match self.constraint {
                    SetConstraint::Any => (0, 0),
                    SetConstraint::FourPiece { .. } => {
                        (count_first.saturating_add(u8::from(candidate_first)), 0)
                    }
                    SetConstraint::TwoPlusTwo { .. } => (
                        count_first.saturating_add(u8::from(candidate_first)),
                        count_second.saturating_add(u8::from(candidate_second)),
                    ),
                };
                (
                    candidate.item_value,
                    candidate.energy_recharge_total,
                    first,
                    second,
                )
            };
            self.chosen[depth] = index;
            if self.dfs(
                depth + 1,
                current_value + item_value,
                current_er + energy_recharge,
                next_first,
                next_second,
            ) {
                return true;
            }
        }
        false
    }
}

fn build_solved_build(
    order: &[usize; SLOT_COUNT],
    candidates: &[Vec<Candidate>; SLOT_COUNT],
    selection: &[usize; SLOT_COUNT],
    target: &BuildTarget,
    baseline: (f64, f64),
) -> OptimizedBuild {
    let mut total_crit = 0.0;
    let mut energy_recharge_total = 0.0;
    for position in 0..SLOT_COUNT {
        if let Some(candidate) = candidates[order[position]].get(selection[position]) {
            total_crit += candidate.crit_rate_total;
            energy_recharge_total += candidate.energy_recharge_total;
        }
    }
    let scale = crit_scale(target.crit_rate_cap, total_crit);
    let mut assignments = Vec::with_capacity(SLOT_COUNT);
    let mut set_counts = BTreeMap::new();
    let mut weighted_rolls = 0.0;
    let mut normalized_sum = 0.0;
    let mut borrowed_owners = BTreeSet::new();
    for position in 0..SLOT_COUNT {
        let slot_index_value = order[position];
        let Some(candidate) = candidates[slot_index_value].get(selection[position]) else {
            continue;
        };
        let slot_weighted = candidate.non_crit_weighted + candidate.crit_weighted * scale;
        let slot_normalized = slot_normalized_score(candidate.main_stat_match, slot_weighted);
        weighted_rolls += slot_weighted;
        normalized_sum += slot_normalized;
        *set_counts.entry(candidate.set_key.clone()).or_insert(0) += 1;
        if let Some(owner) = &candidate.borrowed_from {
            borrowed_owners.insert(owner.clone());
        }
        assignments.push(SlotAssignment {
            slot: candidate.slot,
            artifact_id: candidate.artifact_id.clone(),
            set_key: candidate.set_key.clone(),
            rarity: candidate.rarity,
            level: candidate.level,
            main_stat: candidate.main_stat,
            borrowed_from: candidate.borrowed_from.clone(),
            main_stat_match: candidate.main_stat_match,
            weighted_rolls: slot_weighted,
            normalized_score: slot_normalized,
        });
    }
    assignments.sort_by_key(|assignment| slot_index(assignment.slot));

    let normalized_score = normalized_sum / 5.0;
    let crit_rate_counted = total_crit * scale;
    let crit_rate_capped = total_crit > crit_rate_counted + EPSILON;
    let crit_rate_excess = (total_crit - crit_rate_counted).max(0.0);
    let energy_recharge_shortfall = target
        .energy_recharge_min
        .map_or(0.0, |minimum| (minimum - energy_recharge_total).max(0.0));
    let meets_energy_recharge_min = target
        .energy_recharge_min
        .is_none_or(|minimum| energy_recharge_total + EPSILON >= minimum);

    OptimizedBuild {
        assignments,
        weighted_rolls,
        normalized_score,
        crit_rate_total: total_crit,
        crit_rate_counted,
        crit_rate_capped,
        crit_rate_excess,
        energy_recharge_total,
        energy_recharge_min: target.energy_recharge_min,
        energy_recharge_shortfall,
        meets_energy_recharge_min,
        set_counts,
        baseline_weighted_rolls: baseline.0,
        baseline_normalized_score: baseline.1,
        delta_weighted_rolls: weighted_rolls - baseline.0,
        delta_normalized_score: normalized_score - baseline.1,
        borrowed_owners: borrowed_owners.into_iter().collect(),
    }
}

fn crit_scale(cap: Option<f64>, total_crit_rate: f64) -> f64 {
    cap.map_or(1.0, |cap| {
        if total_crit_rate > cap + EPSILON && total_crit_rate > 0.0 {
            (cap / total_crit_rate).clamp(0.0, 1.0)
        } else {
            1.0
        }
    })
}

fn slot_normalized_score(main_stat_match: f64, weighted_rolls: f64) -> f64 {
    let substat_ratio = (weighted_rolls / FULL_SUBSTAT_ROLLS).clamp(0.0, 1.0);
    (MAIN_STAT_SCORE_SHARE * main_stat_match + SUBSTAT_SCORE_SHARE * substat_ratio) * 100.0
}

const fn slot_index(slot: SlotKey) -> usize {
    match slot {
        SlotKey::Flower => 0,
        SlotKey::Plume => 1,
        SlotKey::Sands => 2,
        SlotKey::Goblet => 3,
        SlotKey::Circlet => 4,
    }
}

#[cfg(test)]
mod tests;
