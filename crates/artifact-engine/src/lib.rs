//! Pure implementation layer for artifact scoring, build targets, and planning.
//!
//! The crate is deliberately independent of `nsh-*`, `genshin-go-core`, `SQLite`,
//! and every platform API. It consumes the bundled game tables and entity catalog
//! from `genshin-data`, so the same deterministic calculations can run in the
//! desktop launcher, tests, or a future companion client.
//!
//! Module map and extension seams for the artifact workspace:
//!
//! - [`model`]: immutable artifact snapshots with derived substat upgrade state,
//!   including conservative fallback for imported snapshots without `rolls`.
//! - [`builds`]: character build targets, set constraints, main/substat weights,
//!   crit-rate caps, energy-recharge floors, and priority.
//! - [`templates`]: lightweight built-in build templates plus element/role
//!   fallbacks validated against the loaded catalog.
//! - [`scoring`]: deterministic weighted effective rolls and a 0–100 normalized
//!   score combining main-stat match with substat rolls.
//! - [`config`]: typed scenario, triage, and resource-planning configuration
//!   persisted as JSON by `genshin-go-core`.
//! - [`triage`]: decoupled quality and supply/demand artifact triage with
//!   protection rules and traceable Chinese rule chains.
//! - [`builds::filters`]: merged per-set, per-slot game filter rules derived
//!   from all enabled build targets.
//! - [`optimizer`]: deterministic multi-demand, multi-scenario branch-and-bound
//!   loadout optimizer with borrow/protected and priority/independent policies,
//!   set constraints, crit-rate caps, energy-recharge floors, cancellation, and
//!   progress callbacks.
//! - [`evaluation`]: priority-ordered waterfall completion evaluation with
//!   per-slot scores, target gaps, short-slot markers, and the whole-inventory
//!   baseline objective `F(I)`.
//! - [`enhance`]: exact discrete-convolution sequential enhancement prediction
//!   with `rolls` / `unactivated_substats` consumption, per-character baseline
//!   thresholds (including 4+1 / 2+2 off-piece rearrangement), starter
//!   estimates, cross-character merge, `excluded_ids`, paging, and cancellation.
//! - [`resource`]: Sanctifying Elixir customization, Dust of Enlightenment
//!   reshaping with the account-wide enlightenment guarantee cycle, and
//!   deterministic H-day natural farming comparisons consuming
//!   [`config::ResourceState`].
//!
//! # Scoring contract
//!
//! Model values use GOOD display units: percentage stats are expressed in
//! percentage points (for example `3.9` for a `3.9%` crit-rate roll) and flat
//! stats keep their integer-like game values. [`scoring::ScoringEngine`] converts
//! the fractional tier values from `genshin-data` into the same display units
//! before calculating.
//!
//! [`scoring::ScoringEngine::score_artifact`] and
//! [`scoring::ScoringEngine::score_set`] return two transparent measures:
//!
//! 1. `weighted_rolls`: every active substat roll is expressed in 5★
//!    maximum-tier equivalents (a maximum 5★ roll is `1.0`; 4★ roll values are
//!    rescaled with the 4★ tier table), multiplied by the target weight in
//!    `0..=100` and divided by `100`. The sum is the weighted effective roll
//!    count. A 5★ level-20 four-initial-substat artifact has nine rolls total,
//!    so `9.0` is the theoretical full substat score.
//! 2. `normalized_score`: a `0..=100` score where main-stat match contributes
//!    `30` points (`accepted main weight / best accepted main weight`) and
//!    substat rolls contribute `70` points (`weighted_rolls / 9.0`, clamped to
//!    `1.0`). The same 0–100 scale is used for every build target; a set score
//!    averages the five slots with missing slots counted as zero, so builds and
//!    artifact combinations compare directly without hardcoded tier constants.
//!
//! Both scores apply the optional crit-rate cap to the artifact-or-contributed
//! crit-rate share and report whether the optional energy-recharge floor is met.

#![expect(
    clippy::must_use_candidate,
    reason = "pure calculation helpers are named for their return value; callers explicitly consume them"
)]

pub mod builds;
pub mod config;
pub mod enhance;
pub mod error;
pub mod evaluation;
pub mod model;
pub mod optimizer;
pub mod resource;
pub mod scoring;
pub mod templates;
#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "test fixtures fail fast with their context"
)]
mod test_support;
pub mod triage;

pub use builds::{
    ArtifactCatalog, BuildRole, BuildTarget, MainStatWeight, SetConstraint, SetEffects,
};
pub use config::{
    AllocationPolicy, ArtifactScenario, EquipmentPolicy, ResourceState, ScenarioPolicy,
    TriageSettings,
};
pub use enhance::{
    EnhanceAnalysis, EnhanceBounds, EnhanceCandidate, EnhanceConfig, EnhanceDistribution,
    EnhanceEngine, EnhanceOutcome, EnhancePage, EnhancePrediction, EnhanceQuery, EnhanceSort,
    EnhanceTargetSummary, substat_distribution,
};
pub use error::EngineError;
pub use evaluation::{
    CharacterCompletion, CompletionStatus, EvaluationConfig, EvaluationEngine, SlotCompletion,
    WaterfallEvaluation,
};
pub use genshin_data::keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey};
pub use model::{Artifact, ArtifactId, ArtifactSubstat, UpgradeState, upgrade_state_for};
pub use optimizer::{
    AllocationConflict, ArtifactOptimizer, CancellationToken, DemandOutcome, DemandSolution,
    InfeasibilityReason, OptimizationObjective, OptimizationProgress, OptimizationRequest,
    OptimizationResult, OptimizationScenario, OptimizedBuild, OptimizerConfig, ProgressPhase,
    SlotAssignment, SolveControl,
};
pub use resource::{
    BASE_DUST_GUARANTEE, DustPlan, DustRecommendation, ELIXIR_BASE_GUARANTEE,
    ENLIGHTENMENT_GUARANTEES, ENLIGHTENMENT_THRESHOLD, ElixirPlan, ElixirRecommendation,
    EnlightenmentStep, FARM_DEFAULT_RESIN_PER_RUN, FARM_DEFAULT_SEED, FARM_DEFAULT_TRIALS,
    FARM_EXTRA_DROP_RATE, FARM_INITIAL_FOUR_RATE, FarmComparison, FarmControl, FarmNaturalOutcome,
    FarmPhase, FarmPlan, FarmProgress, FarmRequest, FarmSlotDiagnostic, ResourceEngine,
    ResourceKind, advance_enlightenment, dust_cost, elixir_cost, main_stat_drop_weights,
    next_enlightenment_guarantee,
};
pub use scoring::{ArtifactScore, ScoringEngine, SetScore, SubstatContribution};
pub use templates::default_targets_for;
pub use triage::{
    HIGH_QUALITY_SCORE, SLOT_KEEP_QUOTA, TriageCategory, TriageEngine, TriageLabels, TriageReport,
    TriageResult, TriageRule, TriageRuleKind, TriageScore, TriageSummary, USABLE_QUALITY_SCORE,
};
