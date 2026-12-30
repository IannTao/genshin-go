//! Typed planner bridge contracts (C4 / #340).
//!
//! Request structs replace untyped JSON payloads and the planner snapshot is
//! nested into `ProfileSnapshot`; generated declarations remain the single
//! source of truth for TSX.

use crate::error_text::NoticeSnapshot;
use crate::profile::contracts::ProfileIconRef;
use nsh_core::element::{JsHost, JsIn, JsOwned, PropError, TsTypes, from_json};
use nsh_core::prelude::*;
use serde_json::Value;

/// Set constraint kind for a build target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PlannerSetKind {
    /// No set constraint.
    #[default]
    Any,
    /// One four-piece set.
    FourPiece,
    /// Two different two-piece sets.
    TwoPlusTwo,
}

impl PlannerSetKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::FourPiece => "fourPiece",
            Self::TwoPlusTwo => "twoPlusTwo",
        }
    }
}

impl JsValue for PlannerSetKind {
    fn ts_type(_types: &mut TsTypes) -> String {
        "\"any\" | \"fourPiece\" | \"twoPlusTwo\"".to_owned()
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        match value.as_string().as_deref() {
            Some("any") => Ok(Self::Any),
            Some("fourPiece") => Ok(Self::FourPiece),
            Some("twoPlusTwo") => Ok(Self::TwoPlusTwo),
            _ => Err(value.expected("a planner set kind")),
        }
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        Ok(JsOwned::new(host, host.new_string(self.as_str())?))
    }
}

/// Request adding one roster character as a build target.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerAddTargetRequest {
    /// Roster character identity.
    pub identity: String,
}

/// Request toggling one target's enabled state.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerTargetEnabledRequest {
    /// Build target id.
    pub target_id: String,
    /// Whether the target participates in optimization.
    pub enabled: bool,
}

/// Request moving one target in priority order.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerMoveTargetRequest {
    /// Build target id.
    pub target_id: String,
    /// `up` or `down`.
    pub direction: String,
}

/// Request carrying one build target id.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerTargetIdRequest {
    /// Build target id.
    pub target_id: String,
}

/// Request carrying one scenario id.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerScenarioIdRequest {
    /// Scenario id.
    pub scenario_id: String,
}

/// Weight entry for one target main stat.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerMainStatWeightInput {
    /// Slot key.
    pub slot: String,
    /// Stat key.
    pub stat: String,
    /// Weight from 0 to 100.
    pub weight: u32,
}

/// Weight entry for one target substat.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerSubstatWeightInput {
    /// Stat key.
    pub key: String,
    /// Weight from 0 to 100.
    pub weight: u32,
}

/// Request saving one edited build target.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerUpdateTargetRequest {
    /// Build target id.
    pub target_id: String,
    /// Enabled state.
    pub enabled: Option<bool>,
    /// Set constraint kind.
    pub set_kind: Option<PlannerSetKind>,
    /// Primary set key.
    pub set_primary: Option<String>,
    /// Secondary set key for two-plus-two.
    pub set_secondary: Option<String>,
    /// Main stat weight rows.
    pub main_stat_weights: Option<Vec<PlannerMainStatWeightInput>>,
    /// Substat weight rows.
    pub substat_weights: Option<Vec<PlannerSubstatWeightInput>>,
    /// Optional crit rate cap.
    pub crit_rate_cap: Option<f64>,
    /// Optional energy recharge minimum.
    pub energy_recharge_min: Option<f64>,
}

/// Request adding one simultaneous-use scenario.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerAddScenarioRequest {
    /// Scenario name.
    pub name: String,
    /// Equipment policy key.
    pub equipment: String,
    /// Allocation policy key.
    pub allocation: String,
}

/// Request updating one simultaneous-use scenario.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerUpdateScenarioRequest {
    /// Scenario id.
    pub scenario_id: String,
    /// Scenario name.
    pub name: String,
    /// Equipment policy key.
    pub equipment: String,
    /// Allocation policy key.
    pub allocation: String,
}

/// Request saving one solved build as a preset.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerSavePresetRequest {
    /// Build target id.
    pub target_id: String,
}

/// Request starting one optimization run.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerRunRequest {
    /// Selected saved scenario id, or null.
    pub selected_scenario_id: Option<String>,
    /// Equipment policy key.
    pub equipment: String,
    /// Allocation policy key.
    pub allocation: String,
    /// Objective key.
    pub objective: String,
}

/// Request refreshing immediate resource recommendations.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceRefreshRequest {
    /// Build target id.
    pub target_id: String,
    /// Whether dust recommendations only consider initial four-substat artifacts.
    pub only_initial_four: bool,
}

/// Request saving resource planning budgets and assumptions.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceSaveRequest {
    /// Optional build target id.
    pub target_id: Option<String>,
    /// Manual elixir budget, or null for automatic inventory budget.
    pub elixir_budget: Option<f64>,
    /// Manual dust budget, or null for automatic inventory budget.
    pub dust_budget: Option<f64>,
    /// Enlightenment progress calibration.
    pub progress: Option<u32>,
    /// Enlightenment stage calibration.
    pub stage: Option<u32>,
    /// Planning days.
    pub days: Option<u32>,
    /// Daily resin.
    pub daily_resin: Option<u32>,
    /// Resin per run.
    pub resin_per_run: Option<u32>,
    /// Whether dust recommendations only consider initial four-substat artifacts.
    pub only_initial_four: Option<bool>,
}

/// Request starting one long-horizon farming comparison.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceLongRequest {
    /// Build target id.
    pub target_id: String,
    /// Whether dust recommendations only consider initial four-substat artifacts.
    pub only_initial_four: bool,
    /// Enlightenment progress calibration.
    pub progress: u32,
    /// Enlightenment stage calibration.
    pub stage: u32,
    /// Planning days.
    pub days: u32,
    /// Daily resin.
    pub daily_resin: u32,
    /// Resin per run.
    pub resin_per_run: Option<u32>,
}

/// Lightweight progress projection for a long-horizon comparison.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceProgress {
    /// Whether a long comparison is running.
    pub active: bool,
    /// Fraction complete from 0 to 1.
    pub progress: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerOption {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerMainStatSlotOption {
    pub slot: String,
    pub slot_label: String,
    pub options: Vec<PlannerOption>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
#[expect(
    clippy::struct_field_names,
    reason = "planner meta projects option lists whose names are fixed by the generated TSX contract"
)]
pub(crate) struct PlannerMeta {
    pub set_options: Vec<PlannerOption>,
    pub main_stat_options: Vec<PlannerMainStatSlotOption>,
    pub substat_options: Vec<PlannerOption>,
    pub equipment_options: Vec<PlannerOption>,
    pub allocation_options: Vec<PlannerOption>,
    pub objective_options: Vec<PlannerOption>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerRosterCandidate {
    pub identity: String,
    pub test_id: String,
    pub key: String,
    pub name: String,
    pub icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerMainWeight {
    pub slot: String,
    pub stat: String,
    pub weight: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerSubstatWeight {
    pub key: String,
    pub label: String,
    pub weight: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerTarget {
    pub target_id: String,
    pub test_id: String,
    pub character_key: String,
    pub character_name: String,
    pub icon: Option<ProfileIconRef>,
    pub purpose: String,
    pub purpose_label: String,
    pub priority: f64,
    pub enabled: bool,
    pub set_kind: PlannerSetKind,
    pub set_primary: Option<String>,
    pub set_secondary: Option<String>,
    pub set_label: String,
    pub main_stat_weights: Vec<PlannerMainWeight>,
    pub substat_weights: Vec<PlannerSubstatWeight>,
    pub crit_rate_cap: Option<f64>,
    pub energy_recharge_min: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerScenario {
    pub scenario_id: String,
    pub test_id: String,
    pub name: String,
    pub equipment: String,
    pub equipment_label: String,
    pub allocation: String,
    pub allocation_label: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerSlotResult {
    pub slot: String,
    pub label: String,
    pub has_artifact: bool,
    pub set_name: Option<String>,
    pub icon: Option<ProfileIconRef>,
    pub main_stat_label: Option<String>,
    pub rarity: Option<f64>,
    pub level: Option<f64>,
    pub normalized_score: f64,
    pub weighted_rolls: f64,
    pub gap_to_target: f64,
    pub weak: bool,
    pub borrowed_from: Option<String>,
    pub borrowed_from_name: Option<String>,
    pub borrowed_label: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerCharacterResult {
    pub target_id: String,
    pub test_id: String,
    pub character_name: String,
    pub icon: Option<ProfileIconRef>,
    pub purpose: String,
    pub purpose_label: String,
    pub priority: f64,
    pub status: String,
    pub status_text: String,
    pub overall_completion: f64,
    pub overall_weighted_rolls: f64,
    pub baseline_normalized_score: f64,
    pub baseline_weighted_rolls: f64,
    pub delta_normalized_score: f64,
    pub delta_weighted_rolls: f64,
    pub overall_gap_to_target: f64,
    pub weakest_slot: Option<String>,
    pub weak_slots: Vec<String>,
    pub weak_slot_labels: Vec<String>,
    pub borrowed_owners: Vec<String>,
    pub conflict_lines: Vec<String>,
    pub slots: Vec<PlannerSlotResult>,
    pub save_name: String,
    pub can_save: bool,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerSlotCompletion {
    pub slot: String,
    pub label: String,
    pub average_score: f64,
    pub progress: f64,
    pub weak_count: f64,
    pub weak: bool,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerConflict {
    pub first_target_id: String,
    pub second_target_id: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResultPolicy {
    pub equipment: String,
    pub equipment_label: String,
    pub allocation: String,
    pub allocation_label: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResult {
    pub cancelled: bool,
    pub baseline_score: f64,
    pub five_star_artifact_count: f64,
    pub total_weighted_rolls: f64,
    pub nodes_explored: f64,
    pub combinations_evaluated: f64,
    pub policy: PlannerResultPolicy,
    pub objective: String,
    pub objective_label: String,
    pub slot_completion: Vec<PlannerSlotCompletion>,
    pub infeasible_summary: Option<String>,
    pub conflicts: Vec<PlannerConflict>,
    pub characters: Vec<PlannerCharacterResult>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerSaveConfirm {
    pub title: String,
    pub description: String,
    pub confirm_label: String,
    pub lines: Vec<String>,
    pub test_id: String,
    pub cancel_test_id: String,
    pub confirm_test_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceCost {
    pub slot: String,
    pub label: String,
    pub cost: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceSlotCosts {
    pub elixir: Vec<PlannerResourceCost>,
    pub dust: Vec<PlannerResourceCost>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceElixirRow {
    pub test_id: String,
    pub slot: String,
    pub slot_label: String,
    pub cost: f64,
    pub affordable: bool,
    pub has_recommendation: bool,
    pub set_key: Option<String>,
    pub set_label: Option<String>,
    pub main_stat_label: Option<String>,
    pub substats_label: Option<String>,
    pub expected_gain: f64,
    pub improvement_probability: f64,
    pub gain_per_cost: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceDustRow {
    pub test_id: String,
    pub artifact_id: String,
    pub set_key: String,
    pub set_label: String,
    pub slot: String,
    pub slot_label: String,
    pub main_stat_label: String,
    pub source_substats_label: String,
    pub locked_substats_label: String,
    pub initial_four: bool,
    pub initial_label: String,
    pub enhancement_rolls: f64,
    pub dust_cost: f64,
    pub affordable: bool,
    pub enlightenment_preview: String,
    pub expected_gain: f64,
    pub improvement_probability: f64,
    pub gain_per_cost: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceReport {
    pub target_id: String,
    pub only_initial_four: bool,
    pub baseline_score: f64,
    pub elixir: PlannerResourceReportElixir,
    pub dust: PlannerResourceReportDust,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceReportElixir {
    pub baseline_score: f64,
    pub rows: Vec<PlannerResourceElixirRow>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceReportDust {
    pub baseline_score: f64,
    pub total: f64,
    pub evaluated_artifacts: f64,
    pub rows: Vec<PlannerResourceDustRow>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerFarmNatural {
    pub expected_gain: f64,
    pub improvement_probability: f64,
    pub mean_score: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerFarmSlotDiagnostic {
    pub slot: String,
    pub label: String,
    pub expected_gain: f64,
    pub improvement_probability: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerFarmComparison {
    pub resource: String,
    pub resource_label: String,
    pub cost: f64,
    pub slot: String,
    pub set_key: Option<String>,
    pub slot_label: String,
    pub locked_substats_label: String,
    pub artifact_id: Option<String>,
    pub immediate_expected_gain: f64,
    pub immediate_probability: f64,
    pub after_expected_gain: f64,
    pub after_probability: f64,
    pub combined_expected_gain: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerFarmResult {
    pub cancelled: bool,
    pub days: f64,
    pub daily_resin: f64,
    pub resin_per_run: f64,
    pub runs: f64,
    pub seed: f64,
    pub trials: f64,
    pub expected_drops_per_trial: f64,
    pub mean_drops_per_trial: f64,
    pub initial_four_ratio: f64,
    pub baseline_score: f64,
    pub natural: PlannerFarmNatural,
    pub slot_diagnostics: Vec<PlannerFarmSlotDiagnostic>,
    pub comparisons: Vec<PlannerFarmComparison>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceLongRun {
    pub running: bool,
    pub progress: f64,
    pub result: Option<PlannerFarmResult>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerResourceSnapshot {
    pub target_id: Option<String>,
    pub only_initial_four: bool,
    pub elixir_budget: f64,
    pub dust_budget: f64,
    pub elixir_budget_source: String,
    pub dust_budget_source: String,
    pub elixir_inventory_quantity: Option<f64>,
    pub dust_inventory_quantity: Option<f64>,
    pub progress: f64,
    pub stage: f64,
    pub next_guarantee: f64,
    pub days: f64,
    pub daily_resin: f64,
    pub resin_per_run: f64,
    pub slot_costs: PlannerResourceSlotCosts,
    pub report: Option<PlannerResourceReport>,
    pub long_run: PlannerResourceLongRun,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlannerSnapshot {
    pub state: String,
    pub uid: Option<String>,
    pub has_snapshot: bool,
    pub has_roster: bool,
    pub captured_text: Option<String>,
    pub roster: Vec<PlannerRosterCandidate>,
    pub targets: Vec<PlannerTarget>,
    pub scenarios: Vec<PlannerScenario>,
    pub meta: PlannerMeta,
    pub result: Option<PlannerResult>,
    pub resource: PlannerResourceSnapshot,
    pub error: Option<String>,
    pub notice: Option<NoticeSnapshot>,
    pub save_confirm: Option<PlannerSaveConfirm>,
}

/// Empty planner snapshot used before the bridge installs or when no UID is active.
pub(crate) fn empty_planner_snapshot() -> PlannerSnapshot {
    PlannerSnapshot {
        state: "noUid".to_owned(),
        uid: None,
        has_snapshot: false,
        has_roster: false,
        captured_text: None,
        roster: Vec::new(),
        targets: Vec::new(),
        scenarios: Vec::new(),
        meta: PlannerMeta {
            set_options: Vec::new(),
            main_stat_options: Vec::new(),
            substat_options: Vec::new(),
            equipment_options: Vec::new(),
            allocation_options: Vec::new(),
            objective_options: Vec::new(),
        },
        result: None,
        resource: PlannerResourceSnapshot {
            target_id: None,
            only_initial_four: false,
            elixir_budget: 0.0,
            dust_budget: 0.0,
            elixir_budget_source: "missing".to_owned(),
            dust_budget_source: "missing".to_owned(),
            elixir_inventory_quantity: None,
            dust_inventory_quantity: None,
            progress: 0.0,
            stage: 0.0,
            next_guarantee: 3.0,
            days: 30.0,
            daily_resin: 180.0,
            resin_per_run: 20.0,
            slot_costs: PlannerResourceSlotCosts {
                elixir: Vec::new(),
                dust: Vec::new(),
            },
            report: None,
            long_run: PlannerResourceLongRun {
                running: false,
                progress: 0.0,
                result: None,
                error: None,
            },
            error: None,
        },
        error: None,
        notice: None,
        save_confirm: None,
    }
}

/// Converts one resource progress JSON projection into the typed response.
pub(crate) fn resource_progress_from_value(value: &Value) -> PlannerResourceProgress {
    from_projection(value, "planner resource progress")
}

/// Converts one typed request into the JSON shape consumed by planner domain functions.
pub(crate) fn request_json<T: JsValue>(request: &T) -> Value {
    nsh_core::element::to_json(request).unwrap_or(Value::Null)
}

/// Records the planner resource progress state into a typed response.
pub(crate) fn resource_progress_for_state(
    state: &super::PlannerUiState,
) -> PlannerResourceProgress {
    resource_progress_from_value(&super::resource_progress_json(state))
}

fn from_projection<T: JsValue + Default>(value: &Value, context: &str) -> T {
    match from_json::<T>(value) {
        Ok(parsed) => parsed,
        Err(error) => {
            log::warn!("{context} 桥接投影转换失败：{}", error.0);
            T::default()
        }
    }
}
