//! Artifact build-planning bridge over `artifact-engine`, `genshin-go-core` and
//! the offline preset store.
//!
//! Target and scenario edits persist through the per-UID configuration tables,
//! optimization runs off the UI thread with a cooperative cancel token, and
//! saving a solved build as a preset only writes local `artifact_presets` rows.

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use artifact_engine::{
    AllocationPolicy, Artifact, ArtifactScenario, ArtifactSetKey, CharacterCompletion,
    CharacterKey, CompletionStatus, DustPlan, ElixirPlan, EquipmentPolicy, EvaluationConfig,
    EvaluationEngine, FARM_DEFAULT_SEED, FARM_DEFAULT_TRIALS, FarmPlan, FarmRequest,
    InfeasibilityReason, MainStatWeight, OptimizationObjective, OptimizationScenario,
    ResourceEngine, ResourceKind, ResourceState, ScenarioPolicy, SetConstraint, SlotAssignment,
    SlotKey, SolveControl, StatKey, WaterfallEvaluation,
    builds::is_substat_key,
    dust_cost, elixir_cost, next_enlightenment_guarantee,
    templates::default_targets_for,
    triage::{purpose_label, slot_label, stat_label},
};
use genshin_go_core::artifact as store;
use serde_json::{Value, json};

use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data},
    error_text::{Notice, danger, local_db},
    inventory::artifact_warehouse,
    local_db::LocalDb,
    presets::{
        self, PresetDraft,
        draft::{
            PresetDraftConversion, PresetDraftHint, PresetDraftMetadata, convert_assignments,
            preset_draft_from_conversion,
        },
    },
    roster::{self, Character},
};

const MAIN_STATS_FLOWER: &[StatKey] = &[StatKey::Hp];
const MAIN_STATS_PLUME: &[StatKey] = &[StatKey::Atk];
const MAIN_STATS_SANDS: &[StatKey] = &[
    StatKey::HpPercent,
    StatKey::AtkPercent,
    StatKey::DefPercent,
    StatKey::ElementalMastery,
    StatKey::EnergyRecharge,
];
const MAIN_STATS_GOBLET: &[StatKey] = &[
    StatKey::HpPercent,
    StatKey::AtkPercent,
    StatKey::DefPercent,
    StatKey::ElementalMastery,
    StatKey::PyroDamageBonus,
    StatKey::HydroDamageBonus,
    StatKey::AnemoDamageBonus,
    StatKey::ElectroDamageBonus,
    StatKey::DendroDamageBonus,
    StatKey::CryoDamageBonus,
    StatKey::GeoDamageBonus,
    StatKey::PhysicalDamageBonus,
];
const MAIN_STATS_CIRCLET: &[StatKey] = &[
    StatKey::HpPercent,
    StatKey::AtkPercent,
    StatKey::DefPercent,
    StatKey::ElementalMastery,
    StatKey::CritRate,
    StatKey::CritDamage,
    StatKey::HealingBonus,
];
const SUBSTAT_KEYS: &[StatKey] = &[
    StatKey::Hp,
    StatKey::HpPercent,
    StatKey::Atk,
    StatKey::AtkPercent,
    StatKey::Def,
    StatKey::DefPercent,
    StatKey::ElementalMastery,
    StatKey::EnergyRecharge,
    StatKey::CritRate,
    StatKey::CritDamage,
];

/// One solved optimization run kept in Rust while the planner remains open.
pub(crate) struct PlannerRun {
    uid: String,
    evaluation: WaterfallEvaluation,
    artifact_levels: BTreeMap<String, (u8, u8)>,
    five_star_artifact_count: usize,
}

/// Pending confirmation before overwriting or sharing a preset binding.
pub(crate) struct SaveConfirm {
    draft: PresetDraft,
    existing_preset_id: Option<i64>,
    title: String,
    description: String,
    confirm_label: String,
    lines: Vec<String>,
}

/// Transient UI state owned by the profile bridge for one active UID.
#[derive(Default)]
pub(crate) struct PlannerUiState {
    pub(crate) uid: Option<String>,
    run: Option<PlannerRun>,
    error: Option<String>,
    save_confirm: Option<SaveConfirm>,
    notice: Option<Notice>,
    cancel: Option<Arc<AtomicBool>>,
    resource: ResourceUiState,
}

impl PlannerUiState {
    /// Clears every transient planner selection and result.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Returns the cooperative cancel token for the currently running solve.
    pub(crate) fn request_cancel(&self) {
        if let Some(token) = &self.cancel {
            token.store(true, Ordering::Relaxed);
        }
    }

    /// Requests cancellation of the running long-horizon resource comparison.
    pub(crate) fn request_resource_cancel(&self) {
        if let Some(token) = &self.resource.cancel {
            token.store(true, Ordering::Relaxed);
        }
    }
}

/// Cached immediate resource report for one target selection.
struct ResourceReport {
    uid: String,
    target_id: String,
    only_initial_four: bool,
    elixir_plan: ElixirPlan,
    dust_plan: DustPlan,
}

/// Transient resource-planning state kept per active UID.
#[derive(Default)]
pub(crate) struct ResourceUiState {
    target_id: Option<String>,
    only_initial_four: bool,
    report: Option<ResourceReport>,
    error: Option<String>,
    long_run: Option<ResourceLongRun>,
    long_error: Option<String>,
    long_progress: Option<Arc<AtomicU64>>,
    cancel: Option<Arc<AtomicBool>>,
}

struct ResourceLongRun {
    uid: String,
    plan: FarmPlan,
}

fn slot_main_stats(slot: SlotKey) -> &'static [StatKey] {
    match slot {
        SlotKey::Flower => MAIN_STATS_FLOWER,
        SlotKey::Plume => MAIN_STATS_PLUME,
        SlotKey::Sands => MAIN_STATS_SANDS,
        SlotKey::Goblet => MAIN_STATS_GOBLET,
        SlotKey::Circlet => MAIN_STATS_CIRCLET,
    }
}

fn notice_json(notice: &Notice) -> Value {
    json!({
        "tone": crate::error_text::tone_key(notice.tone()),
        "message": notice.message(),
    })
}

fn sanitized(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect()
}

fn target_test_id(target_id: &str) -> String {
    format!("planner-target-{}", sanitized(target_id))
}

fn roster_identity(character: &Character) -> String {
    character
        .guid
        .as_deref()
        .map(str::trim)
        .filter(|guid| !guid.is_empty())
        .map_or_else(
            || {
                format!(
                    "{}:{}",
                    character.key,
                    character.element.as_deref().unwrap_or_default()
                )
            },
            str::to_owned,
        )
}

fn character_name(data: Option<&Data>, key: &str) -> String {
    data.and_then(|data| {
        let entry = data.by_good_key(key)?;
        (entry.category() == EncyclopediaCategory::Characters).then(|| data.name(entry).to_owned())
    })
    .unwrap_or_else(|| "未识别的角色".to_owned())
}

fn key_character_name(data: Option<&Data>, key: &CharacterKey) -> String {
    character_name(data, key.as_str())
}

fn set_name(data: Option<&Data>, key: &str) -> String {
    data.and_then(|data| {
        crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::ArtifactSets, key)
            .map(|entry| data.name(entry).to_owned())
    })
    .unwrap_or_else(|| "未识别的圣遗物".to_owned())
}

fn equipment_key(policy: EquipmentPolicy) -> &'static str {
    match policy {
        EquipmentPolicy::Borrow => "borrow",
        EquipmentPolicy::Protected => "protected",
    }
}

fn equipment_label(policy: EquipmentPolicy) -> &'static str {
    match policy {
        EquipmentPolicy::Borrow => "允许借用其他角色装备",
        EquipmentPolicy::Protected => "仅用闲置与本角色装备",
    }
}

fn allocation_key(policy: AllocationPolicy) -> &'static str {
    match policy {
        AllocationPolicy::Priority => "priority",
        AllocationPolicy::Independent => "independent",
    }
}

fn allocation_label(policy: AllocationPolicy) -> &'static str {
    match policy {
        AllocationPolicy::Priority => "按优先级独占",
        AllocationPolicy::Independent => "独立求最优",
    }
}

fn objective_key(objective: OptimizationObjective) -> &'static str {
    match objective {
        OptimizationObjective::WeightedRolls => "weightedRolls",
        OptimizationObjective::NormalizedScore => "normalizedScore",
    }
}

fn objective_label(objective: OptimizationObjective) -> &'static str {
    match objective {
        OptimizationObjective::WeightedRolls => "加权有效词条",
        OptimizationObjective::NormalizedScore => "归一化评分",
    }
}

fn parse_equipment(value: Option<&str>, fallback: EquipmentPolicy) -> EquipmentPolicy {
    match value {
        Some("borrow") => EquipmentPolicy::Borrow,
        Some("protected") => EquipmentPolicy::Protected,
        _ => fallback,
    }
}

fn parse_allocation(value: Option<&str>, fallback: AllocationPolicy) -> AllocationPolicy {
    match value {
        Some("independent") => AllocationPolicy::Independent,
        Some("priority") => AllocationPolicy::Priority,
        _ => fallback,
    }
}

fn parse_objective(value: Option<&str>) -> OptimizationObjective {
    match value {
        Some("normalizedScore") => OptimizationObjective::NormalizedScore,
        _ => OptimizationObjective::WeightedRolls,
    }
}

fn meta_json(data: Option<&Data>) -> Value {
    let set_options: Vec<Value> = data.map_or_else(Vec::new, |data| {
        data.catalog()
            .artifact_sets
            .iter()
            .map(|set| {
                json!({
                    "value": set.key.as_str(),
                    "label": set.name,
                })
            })
            .collect()
    });
    let main_stat_options: Vec<Value> = SlotKey::ALL
        .iter()
        .map(|slot| {
            json!({
                "slot": slot.as_key(),
                "slotLabel": slot_label(*slot),
                "options": slot_main_stats(*slot)
                    .iter()
                    .map(|stat| json!({
                        "value": stat.as_key(),
                        "label": stat_label(*stat),
                    }))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    let substat_options: Vec<Value> = SUBSTAT_KEYS
        .iter()
        .map(|stat| {
            json!({
                "value": stat.as_key(),
                "label": stat_label(*stat),
            })
        })
        .collect();
    json!({
        "setOptions": set_options,
        "mainStatOptions": main_stat_options,
        "substatOptions": substat_options,
        "equipmentOptions": [
            { "value": "protected", "label": equipment_label(EquipmentPolicy::Protected) },
            { "value": "borrow", "label": equipment_label(EquipmentPolicy::Borrow) },
        ],
        "allocationOptions": [
            { "value": "priority", "label": allocation_label(AllocationPolicy::Priority) },
            { "value": "independent", "label": allocation_label(AllocationPolicy::Independent) },
        ],
        "objectiveOptions": [
            { "value": "weightedRolls", "label": objective_label(OptimizationObjective::WeightedRolls) },
            { "value": "normalizedScore", "label": objective_label(OptimizationObjective::NormalizedScore) },
        ],
    })
}

fn set_summary(data: Option<&Data>, constraint: &SetConstraint) -> String {
    match constraint {
        SetConstraint::Any => "散件".to_owned(),
        SetConstraint::FourPiece { set_key } => {
            format!("{} 4 件套", set_name(data, set_key.as_str()))
        }
        SetConstraint::TwoPlusTwo { first, second } => format!(
            "{} 2 + {} 2",
            set_name(data, first.as_str()),
            set_name(data, second.as_str())
        ),
    }
}

fn character_icon_json(key: &str, config_id: Option<&str>, data: Option<&Data>) -> Value {
    let rarity = data.and_then(|data| {
        let entry = data.by_good_key(key)?;
        data.rarity(entry)
            .map(genshin_go_core::encyclopedia::entities::Rarity::value)
    });
    json!({
        "kind": "character",
        "key": key,
        "configId": config_id,
        "rarity": rarity,
    })
}

fn target_json(
    target: &artifact_engine::BuildTarget,
    data: Option<&Data>,
    characters: &[Character],
) -> Value {
    let (set_kind, set_primary, set_secondary) = match &target.set_constraint {
        SetConstraint::Any => ("any", Value::Null, Value::Null),
        SetConstraint::FourPiece { set_key } => ("fourPiece", json!(set_key.as_str()), Value::Null),
        SetConstraint::TwoPlusTwo { first, second } => {
            ("twoPlusTwo", json!(first.as_str()), json!(second.as_str()))
        }
    };
    let main_weights: Vec<Value> = target
        .main_stat_weights
        .iter()
        .map(|weight| {
            json!({
                "slot": weight.slot.as_key(),
                "stat": weight.stat.as_key(),
                "weight": weight.weight,
            })
        })
        .collect();
    let substat_weights: Vec<Value> = SUBSTAT_KEYS
        .iter()
        .map(|stat| {
            json!({
                "key": stat.as_key(),
                "label": stat_label(*stat),
                "weight": target.substat_weight(*stat),
            })
        })
        .collect();
    let config_id = characters
        .iter()
        .find(|character| character.key == target.character_key.as_str())
        .and_then(|character| character.config_id.as_deref());
    json!({
        "targetId": target.target_id,
        "testId": target_test_id(&target.target_id),
        "characterKey": target.character_key.as_str(),
        "characterName": character_name(data, target.character_key.as_str()),
        "icon": character_icon_json(target.character_key.as_str(), config_id, data),
        "purpose": target.purpose,
        "purposeLabel": purpose_label(&target.purpose),
        "priority": target.priority,
        "enabled": target.enabled,
        "setKind": set_kind,
        "setPrimary": set_primary,
        "setSecondary": set_secondary,
        "setLabel": set_summary(data, &target.set_constraint),
        "mainStatWeights": main_weights,
        "substatWeights": substat_weights,
        "critRateCap": target.crit_rate_cap,
        "energyRechargeMin": target.energy_recharge_min,
    })
}

fn scenario_json(scenario: &ArtifactScenario) -> Value {
    json!({
        "scenarioId": scenario.scenario_id,
        "testId": format!("planner-scenario-{}", sanitized(&scenario.scenario_id)),
        "name": scenario.name,
        "equipment": equipment_key(scenario.policy.equipment),
        "equipmentLabel": equipment_label(scenario.policy.equipment),
        "allocation": allocation_key(scenario.policy.allocation),
        "allocationLabel": allocation_label(scenario.policy.allocation),
    })
}

fn roster_json(
    characters: &[Character],
    targets: &[artifact_engine::BuildTarget],
    data: Option<&Data>,
) -> Vec<Value> {
    let configured: std::collections::BTreeSet<&str> = targets
        .iter()
        .map(|target| target.character_key.as_str())
        .collect();
    characters
        .iter()
        .filter(|character| !configured.contains(character.key.as_str()))
        .map(|character| {
            let name = character_name(data, &character.key);
            let identity = roster_identity(character);
            let rarity = data.and_then(|data| {
                let entry = data.by_good_key(&character.key)?;
                data.rarity(entry)
                    .map(genshin_go_core::encyclopedia::entities::Rarity::value)
            });
            json!({
                "identity": identity,
                "testId": format!("planner-add-target-{}", sanitized(&identity)),
                "key": character.key,
                "name": name,
                "icon": {
                    "kind": "character",
                    "key": character.key,
                    "configId": character.config_id,
                    "rarity": rarity,
                },
            })
        })
        .collect()
}

fn saved_targets(db: &LocalDb, uid: &str) -> Result<Vec<artifact_engine::BuildTarget>, String> {
    store::list_build_targets(db, uid)
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn round3(value: f64) -> f64 {
    (value * 1_000.0).round() / 1_000.0
}

fn round4(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

fn slot_costs_json() -> Value {
    json!({
        "elixir": SlotKey::ALL
            .iter()
            .map(|slot| json!({
                "slot": slot.as_key(),
                "label": slot_label(*slot),
                "cost": elixir_cost(*slot),
            }))
            .collect::<Vec<_>>(),
        "dust": SlotKey::ALL
            .iter()
            .map(|slot| json!({
                "slot": slot.as_key(),
                "label": slot_label(*slot),
                "cost": dust_cost(*slot),
            }))
            .collect::<Vec<_>>(),
    })
}

fn empty_resource_json() -> Value {
    json!({
        "targetId": Value::Null,
        "onlyInitialFour": false,
        "elixirBudget": 0,
        "dustBudget": 0,
        "elixirBudgetSource": "missing",
        "dustBudgetSource": "missing",
        "elixirInventoryQuantity": Value::Null,
        "dustInventoryQuantity": Value::Null,
        "progress": 0,
        "stage": 0,
        "nextGuarantee": 3,
        "days": ResourceState::default().planning_days,
        "dailyResin": ResourceState::default().daily_resin,
        "resinPerRun": ResourceState::default().resin_per_run,
        "slotCosts": slot_costs_json(),
        "report": Value::Null,
        "longRun": {
            "running": false,
            "progress": 0.0,
            "result": Value::Null,
            "error": Value::Null,
        },
        "error": Value::Null,
    })
}

fn budget_source(manual: Option<u32>, inventory: Option<u32>) -> &'static str {
    if manual.is_some() {
        "manual"
    } else if inventory.is_some() {
        "inventory"
    } else {
        "missing"
    }
}

fn enlightenment_preview_label(step: &artifact_engine::EnlightenmentStep) -> String {
    if step.crossed {
        let base = format!(
            "{}/6 → 6/6 · 触发 {} 次保底",
            step.progress_before, step.guarantee
        );
        if step.progress_after > 0 {
            format!("{base} · 余 {}/6", step.progress_after)
        } else {
            base
        }
    } else {
        format!(
            "{}/6 → {}/6 · 本次保底 {} 次",
            step.progress_before, step.progress_after, step.guarantee
        )
    }
}

fn farm_plan_json(plan: &FarmPlan, data: Option<&Data>) -> Value {
    let slot_diagnostics: Vec<Value> = plan
        .slot_diagnostics
        .iter()
        .map(|item| {
            json!({
                "slot": item.slot.as_key(),
                "label": slot_label(item.slot),
                "expectedGain": round3(item.expected_gain),
                "improvementProbability": round4(item.improvement_probability),
            })
        })
        .collect();
    let comparisons: Vec<Value> = plan
        .comparisons
        .iter()
        .map(|item| {
            let (resource, resource_label) = match item.resource {
                ResourceKind::Elixir => ("elixir", "祝圣之霜"),
                ResourceKind::Dust => ("dust", "启圣之尘"),
            };
            let locked_labels: Vec<&str> = item
                .locked_substats
                .iter()
                .map(|stat| stat_label(*stat))
                .collect();
            json!({
                "resource": resource,
                "resourceLabel": resource_label,
                "cost": item.cost,
                "slot": item.slot.as_key(),
                "setKey": item.set_key.as_str(),
                "slotLabel": slot_label(item.slot),
                "lockedSubstatsLabel": locked_labels.join(" + "),
                "artifactId": item.artifact_id.as_ref().map(artifact_engine::ArtifactId::as_str),
                "immediateExpectedGain": round3(item.immediate_expected_gain),
                "immediateProbability": round4(item.immediate_probability),
                "afterExpectedGain": round3(item.after_expected_gain),
                "afterProbability": round4(item.after_probability),
                "combinedExpectedGain": round3(item.combined_expected_gain),
            })
        })
        .collect();
    let _ = data;
    json!({
        "cancelled": plan.cancelled,
        "days": plan.days,
        "dailyResin": plan.daily_resin,
        "resinPerRun": plan.resin_per_run,
        "runs": plan.runs,
        "seed": plan.seed,
        "trials": plan.trials,
        "expectedDropsPerTrial": round2(plan.expected_drops_per_trial),
        "meanDropsPerTrial": round2(plan.mean_drops_per_trial),
        "initialFourRatio": round4(plan.initial_four_ratio),
        "baselineScore": round2(plan.baseline_score),
        "natural": {
            "expectedGain": round3(plan.natural.expected_gain),
            "improvementProbability": round4(plan.natural.improvement_probability),
            "meanScore": round2(plan.natural.mean_score),
        },
        "slotDiagnostics": slot_diagnostics,
        "comparisons": comparisons,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one resource projection keeps configuration, elixir rows, dust rows and farming result together"
)]
fn resource_json(
    data: Option<&Data>,
    state: &ResourceState,
    materials: &store::ArtifactMaterialQuantities,
    ui: &ResourceUiState,
    uid: &str,
) -> Value {
    let elixir_inventory = materials.sanctifying_elixir;
    let dust_inventory = materials.dust_of_enlightenment;
    let elixir_budget = state.elixir_budget.or(elixir_inventory).unwrap_or(0);
    let dust_budget = state.dust_budget.or(dust_inventory).unwrap_or(0);
    let target_id = ui.target_id.clone();
    let report = ui
        .report
        .as_ref()
        .filter(|report| {
            report.uid == uid
                && report.only_initial_four == ui.only_initial_four
                && target_id.as_deref() == Some(report.target_id.as_str())
        })
        .map_or(Value::Null, |report| {
            let mut elixir_rows = Vec::with_capacity(SlotKey::ALL.len());
            for slot in SlotKey::ALL {
                let recommendation = report
                    .elixir_plan
                    .recommendations
                    .iter()
                    .find(|item| item.slot == *slot);
                let cost = elixir_cost(*slot);
                let row = match recommendation {
                    Some(item) => json!({
                        "testId": format!("planner-resource-elixir-{}", slot.as_key()),
                        "slot": slot.as_key(),
                        "slotLabel": slot_label(*slot),
                        "cost": cost,
                        "affordable": cost <= elixir_budget,
                        "hasRecommendation": true,
                        "setKey": item.set_key.as_str(),
                        "setLabel": set_name(data, item.set_key.as_str()),
                        "mainStatLabel": stat_label(item.main_stat),
                        "substatsLabel": format!(
                            "{} + {}",
                            stat_label(item.substats[0]),
                            stat_label(item.substats[1])
                        ),
                        "expectedGain": round3(item.expected_gain),
                        "improvementProbability": round4(item.improvement_probability),
                        "gainPerCost": round3(item.gain_per_cost),
                    }),
                    None => json!({
                        "testId": format!("planner-resource-elixir-{}", slot.as_key()),
                        "slot": slot.as_key(),
                        "slotLabel": slot_label(*slot),
                        "cost": cost,
                        "affordable": cost <= elixir_budget,
                        "hasRecommendation": false,
                        "setKey": Value::Null,
                        "setLabel": Value::Null,
                        "mainStatLabel": Value::Null,
                        "substatsLabel": Value::Null,
                        "expectedGain": 0.0,
                        "improvementProbability": 0.0,
                        "gainPerCost": 0.0,
                    }),
                };
                elixir_rows.push(row);
            }
            let dust_rows: Vec<Value> = report
                .dust_plan
                .recommendations
                .iter()
                .take(8)
                .map(|item| {
                    let source_labels: Vec<&str> = item
                        .source_substats
                        .iter()
                        .map(|stat| stat_label(*stat))
                        .collect();
                    let locked_labels: Vec<&str> = item
                        .locked_substats
                        .iter()
                        .map(|stat| stat_label(*stat))
                        .collect();
                    json!({
                        "testId": format!("planner-resource-dust-{}", sanitized(item.artifact_id.as_str())),
                        "artifactId": item.artifact_id.as_str(),
                        "setKey": item.set_key.as_str(),
                        "setLabel": set_name(data, item.set_key.as_str()),
                        "slot": item.slot.as_key(),
                        "slotLabel": slot_label(item.slot),
                        "mainStatLabel": stat_label(item.main_stat),
                        "sourceSubstatsLabel": source_labels.join(" + "),
                        "lockedSubstatsLabel": locked_labels.join(" + "),
                        "initialFour": item.initial_substat_count == 4,
                        "initialLabel": if item.initial_substat_count == 4 {
                            "初始 4 词条"
                        } else {
                            "初始 3 词条"
                        },
                        "enhancementRolls": item.enhancement_rolls,
                        "dustCost": item.dust_cost,
                        "affordable": item.dust_cost <= dust_budget,
                        "enlightenmentPreview": enlightenment_preview_label(&item.enlightenment),
                        "expectedGain": round3(item.expected_gain),
                        "improvementProbability": round4(item.improvement_probability),
                        "gainPerCost": round3(item.gain_per_cost),
                    })
                })
                .collect();
            json!({
                "targetId": report.target_id,
                "onlyInitialFour": report.only_initial_four,
                "baselineScore": round2(report.elixir_plan.baseline_score),
                "elixir": {
                    "baselineScore": round2(report.elixir_plan.baseline_score),
                    "rows": elixir_rows,
                },
                "dust": {
                    "baselineScore": round2(report.dust_plan.baseline_score),
                    "total": report.dust_plan.recommendations.len(),
                    "evaluatedArtifacts": report.dust_plan.evaluated_artifacts,
                    "rows": dust_rows,
                },
            })
        });
    let long_progress = ui.long_progress.as_ref().map_or(0.0, |progress| {
        let stored = progress.load(Ordering::Relaxed);
        f64::from_bits(stored).clamp(0.0, 1.0)
    });
    let long_result = ui
        .long_run
        .as_ref()
        .filter(|run| run.uid == uid)
        .map_or(Value::Null, |run| farm_plan_json(&run.plan, data));
    json!({
        "targetId": target_id,
        "onlyInitialFour": ui.only_initial_four,
        "elixirBudget": elixir_budget,
        "dustBudget": dust_budget,
        "elixirBudgetSource": budget_source(state.elixir_budget, elixir_inventory),
        "dustBudgetSource": budget_source(state.dust_budget, dust_inventory),
        "elixirInventoryQuantity": elixir_inventory,
        "dustInventoryQuantity": dust_inventory,
        "progress": state.enlightenment_progress,
        "stage": state.enlightenment_stage,
        "nextGuarantee": next_enlightenment_guarantee(state.enlightenment_stage),
        "days": state.planning_days,
        "dailyResin": state.daily_resin,
        "resinPerRun": state.resin_per_run,
        "slotCosts": slot_costs_json(),
        "report": report,
        "longRun": {
            "running": ui.long_run.is_none() && ui.cancel.is_some(),
            "progress": long_progress.clamp(0.0, 1.0),
            "result": long_result,
            "error": ui.long_error,
        },
        "error": ui.error,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one snapshot projection keeps availability, configuration, metadata, result and confirmation together"
)]
fn snapshot_success_json(
    db: Option<&LocalDb>,
    uid: Option<&str>,
    data: Option<&Data>,
    state: &PlannerUiState,
    roster_override: Option<&[Character]>,
) -> Value {
    let meta = meta_json(data);
    let Some(uid) = uid else {
        return json!({
            "state": "noUid",
            "uid": Value::Null,
            "hasSnapshot": false,
            "hasRoster": false,
            "capturedText": Value::Null,
            "roster": [],
            "targets": [],
            "scenarios": [],
            "meta": meta,
            "result": Value::Null,
            "resource": empty_resource_json(),
            "error": Value::Null,
            "notice": Value::Null,
            "saveConfirm": Value::Null,
        });
    };
    let Some(db) = db else {
        return json!({
            "state": "error",
            "uid": uid,
            "hasSnapshot": false,
            "hasRoster": false,
            "capturedText": Value::Null,
            "roster": [],
            "targets": [],
            "scenarios": [],
            "meta": meta,
            "result": Value::Null,
            "resource": empty_resource_json(),
            "error": "本机数据暂不可用",
            "notice": Value::Null,
            "saveConfirm": Value::Null,
        });
    };
    let (targets, targets_error) = match saved_targets(db, uid) {
        Ok(targets) => (targets, None),
        Err(error) => (
            Vec::new(),
            Some(format!("无法读取配装目标：{}", local_db(&error))),
        ),
    };
    let (scenarios, scenarios_error) = match store::list_scenarios(db, uid) {
        Ok(scenarios) => (scenarios, None),
        Err(error) => (
            Vec::new(),
            Some(format!("无法读取同时使用场景：{}", local_db(&error))),
        ),
    };
    let loaded_characters;
    let characters = if let Some(characters) = roster_override {
        characters
    } else {
        loaded_characters = roster::load(db, uid)
            .ok()
            .flatten()
            .map_or_else(Vec::new, |roster| roster.characters);
        &loaded_characters
    };
    let snapshot_header = genshin_go_core::inventory::store::list(db, uid)
        .ok()
        .and_then(|headers| {
            headers
                .into_iter()
                .find(|header| header.coverage & crate::inventory::ARTIFACTS != 0)
        });
    let has_snapshot = snapshot_header.is_some();
    let captured_text = snapshot_header.map(|header| {
        crate::profile::snapshot_time_from_raw(&header.captured_at).map_or_else(
            || {
                format!(
                    "采集时间：{}",
                    crate::inventory::archive::CaptureTime::format_display(&header.captured_at)
                )
            },
            |time| format!("采集时间：{} · {}", time.display, time.relative),
        )
    });
    let (resource_state, resource_state_error) = match store::load_resource_state(db, uid) {
        Ok(state) => (state, None),
        Err(error) => (
            ResourceState::default(),
            Some(format!("无法读取霜尘规划状态：{}", local_db(&error))),
        ),
    };
    let materials = store::latest_artifact_materials(db, uid).unwrap_or_default();
    let resource = resource_json(data, &resource_state, &materials, &state.resource, uid);
    let error = state
        .error
        .clone()
        .or(targets_error)
        .or(scenarios_error)
        .or(resource_state_error);
    let state_key = if error.is_some() {
        "error"
    } else if has_snapshot {
        "ready"
    } else {
        "noSnapshot"
    };
    let result = state
        .run
        .as_ref()
        .filter(|run| run.uid == uid)
        .map_or(Value::Null, |run| {
            result_json(run, data, &targets, characters)
        });
    let save_confirm = state
        .save_confirm
        .as_ref()
        .filter(|confirm| confirm.draft.uid == uid)
        .map_or(Value::Null, |confirm| {
            json!({
                "title": confirm.title,
                "description": confirm.description,
                "confirmLabel": confirm.confirm_label,
                "lines": confirm.lines,
                "testId": "planner-save-dialog",
                "cancelTestId": "planner-save-cancel",
                "confirmTestId": "planner-save-confirm",
            })
        });
    json!({
        "state": state_key,
        "uid": uid,
        "hasSnapshot": has_snapshot,
        "hasRoster": !characters.is_empty(),
        "capturedText": captured_text,
        "roster": roster_json(characters, &targets, data),
        "targets": targets
            .iter()
            .map(|target| target_json(target, data, characters))
            .collect::<Vec<_>>(),
        "scenarios": scenarios.iter().map(scenario_json).collect::<Vec<_>>(),
        "meta": meta,
        "result": result,
        "resource": resource,
        "error": error,
        "notice": state.notice.as_ref().map(notice_json),
        "saveConfirm": save_confirm,
    })
}

/// Projects the full planner state for the active UID and transient run.
#[cfg(test)]
pub(crate) fn snapshot_json(
    db: Result<&LocalDb, &String>,
    uid: Option<&str>,
    data: Option<&Data>,
    state: &PlannerUiState,
) -> Value {
    let db = db.ok();
    snapshot_success_json(db, uid, data, state, None)
}

/// Projects the planner snapshot reusing an already loaded owned-character roster.
pub(crate) fn snapshot_json_with_roster(
    db: Result<&LocalDb, &String>,
    uid: Option<&str>,
    data: Option<&Data>,
    state: &PlannerUiState,
    characters: &[Character],
) -> Value {
    let db = db.ok();
    snapshot_success_json(db, uid, data, state, Some(characters))
}

/// Projects the empty planner snapshot used before the bridge installs.
pub(crate) fn empty_snapshot_json() -> Value {
    snapshot_success_json(None, None, None, &PlannerUiState::default(), None)
}

fn reason_text(reason: &InfeasibilityReason) -> String {
    match reason {
        InfeasibilityReason::MissingSlotCandidates { slots } => format!(
            "缺少可用部位：{}",
            slots
                .iter()
                .map(|slot| slot_label(*slot))
                .collect::<Vec<_>>()
                .join("、")
        ),
        InfeasibilityReason::SetConstraintUnsatisfiable => "套装条件无法满足".to_owned(),
        InfeasibilityReason::EnergyRechargeFloorUnreachable { required, maximum } => {
            format!("元素充能下限无法达成：需要 {required:.1}，最高 {maximum:.1}")
        }
        InfeasibilityReason::Cancelled => "已取消".to_owned(),
    }
}

fn completion_status(completion: &CharacterCompletion) -> (&'static str, String) {
    match &completion.status {
        CompletionStatus::Solved => ("solved", "已完成".to_owned()),
        CompletionStatus::Infeasible { reason } => ("infeasible", reason_text(reason)),
        CompletionStatus::Cancelled => ("cancelled", "已取消".to_owned()),
    }
}

fn default_preset_name(character_name: &str, purpose: &str) -> String {
    format!("{character_name} · {}配装", purpose_label(purpose))
}

fn slot_artifact_json(
    slot: &artifact_engine::SlotCompletion,
    run: &PlannerRun,
    data: Option<&Data>,
) -> Value {
    let artifact = slot.artifact_id.as_ref().and_then(|id| {
        run.artifact_levels.get(id.as_str()).map(|(rarity, level)| {
            json!({
                "rarity": rarity,
                "level": level,
            })
        })
    });
    let borrowed_name = slot
        .borrowed_from
        .as_ref()
        .map(|owner| key_character_name(data, owner));
    let has_artifact = slot.artifact_id.is_some();
    let icon = if has_artifact {
        let rarity = artifact
            .as_ref()
            .and_then(|item| item.get("rarity"))
            .and_then(Value::as_u64)
            .and_then(|value| u8::try_from(value).ok())
            .unwrap_or(5);
        json!({
            "kind": "artifact",
            "setKey": slot.set_key.as_ref().map_or("", ArtifactSetKey::as_str),
            "slot": slot.slot.as_key(),
            "rarity": rarity,
        })
    } else {
        Value::Null
    };
    json!({
        "slot": slot.slot.as_key(),
        "label": slot_label(slot.slot),
        "hasArtifact": has_artifact,
        "setName": slot.set_key.as_ref().map(|key| set_name(data, key.as_str())),
        "icon": icon,
        "mainStatLabel": slot.main_stat.map(stat_label),
        "rarity": artifact.as_ref().and_then(|item| item.get("rarity")).cloned().unwrap_or(Value::Null),
        "level": artifact.as_ref().and_then(|item| item.get("level")).cloned().unwrap_or(Value::Null),
        "normalizedScore": round1(slot.normalized_score),
        "weightedRolls": round1(slot.weighted_rolls),
        "gapToTarget": round1(slot.gap_to_target),
        "weak": slot.weak,
        "borrowedFrom": slot.borrowed_from.as_ref().map(CharacterKey::as_str),
        "borrowedFromName": borrowed_name,
        "borrowedLabel": borrowed_name.as_ref().map(|name| format!("借自 {name}")),
    })
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

#[expect(
    clippy::too_many_lines,
    reason = "one projection keeps waterfall completion, slot rows, conflicts and aggregate short-slot progress together"
)]
fn result_json(
    run: &PlannerRun,
    data: Option<&Data>,
    targets: &[artifact_engine::BuildTarget],
    characters: &[Character],
) -> Value {
    let evaluation = &run.evaluation;
    let target_character = |target_id: &str| -> String {
        targets
            .iter()
            .find(|target| target.target_id == target_id)
            .map_or_else(
                || "未识别的角色".to_owned(),
                |target| character_name(data, target.character_key.as_str()),
            )
    };
    let mut rows = Vec::with_capacity(evaluation.characters.len());
    let mut child_by_target: BTreeMap<&str, &Character> = BTreeMap::new();
    for completion in &evaluation.characters {
        if let Some(child) = characters
            .iter()
            .find(|character| character.key == completion.character_key.as_str())
        {
            child_by_target.insert(completion.target_id.as_str(), child);
        }
        let (status, status_text) = completion_status(completion);
        let character_name = key_character_name(data, &completion.character_key);
        let mut conflict_lines = Vec::new();
        for conflict in &evaluation.conflicts {
            let other = if conflict.first_target_id == completion.target_id {
                &conflict.second_target_id
            } else if conflict.second_target_id == completion.target_id {
                &conflict.first_target_id
            } else {
                continue;
            };
            conflict_lines.push(format!(
                "与 {} 共用 {} 件圣遗物",
                target_character(other),
                conflict.shared_artifact_ids.len()
            ));
        }
        let weak_labels: Vec<&str> = completion
            .weak_slots
            .iter()
            .map(|slot| slot_label(*slot))
            .collect();
        let slots: Vec<Value> = completion
            .slots
            .iter()
            .map(|slot| slot_artifact_json(slot, run, data))
            .collect();
        let save_name = default_preset_name(&character_name, &completion.purpose);
        let config_id = child_by_target
            .get(completion.target_id.as_str())
            .and_then(|character| character.config_id.as_deref());
        rows.push(json!({
            "targetId": completion.target_id,
            "testId": format!("planner-result-{}", sanitized(&completion.target_id)),
            "characterName": character_name,
            "icon": character_icon_json(
                completion.character_key.as_str(),
                config_id,
                data,
            ),
            "purpose": completion.purpose,
            "purposeLabel": purpose_label(&completion.purpose),
            "priority": completion.priority,
            "status": status,
            "statusText": status_text,
            "overallCompletion": round1(completion.overall_completion),
            "overallWeightedRolls": round1(completion.overall_weighted_rolls),
            "baselineNormalizedScore": round1(completion.baseline_normalized_score),
            "baselineWeightedRolls": round1(completion.baseline_weighted_rolls),
            "deltaNormalizedScore": round1(completion.delta_normalized_score),
            "deltaWeightedRolls": round1(completion.delta_weighted_rolls),
            "overallGapToTarget": round1(completion.overall_gap_to_target),
            "weakestSlot": completion.weakest_slot.map(SlotKey::as_key),
            "weakSlots": completion.weak_slots.iter().map(|slot| slot.as_key()).collect::<Vec<_>>(),
            "weakSlotLabels": weak_labels,
            "borrowedOwners": completion.borrowed_owners.iter().map(|owner| key_character_name(data, owner)).collect::<Vec<_>>(),
            "conflictLines": conflict_lines,
            "slots": slots,
            "saveName": save_name,
            "canSave": status == "solved",
        }));
    }
    let solved: Vec<&CharacterCompletion> = evaluation
        .characters
        .iter()
        .filter(|completion| matches!(completion.status, CompletionStatus::Solved))
        .collect();
    let slot_completion: Vec<Value> = SlotKey::ALL
        .iter()
        .map(|slot| {
            let scores: Vec<f64> = solved
                .iter()
                .filter_map(|completion| {
                    completion
                        .slots
                        .iter()
                        .find(|item| item.slot == *slot)
                        .map(|item| item.normalized_score)
                })
                .collect();
            let average = if scores.is_empty() {
                0.0
            } else {
                scores.iter().sum::<f64>() / f64::from(u32::try_from(scores.len()).unwrap_or(1))
            };
            let weak_count = solved
                .iter()
                .filter(|completion| {
                    completion
                        .slots
                        .iter()
                        .find(|item| item.slot == *slot)
                        .is_some_and(|item| item.weak)
                })
                .count();
            let weak = !solved.is_empty() && (weak_count > 0 || average < 60.0);
            json!({
                "slot": slot.as_key(),
                "label": slot_label(*slot),
                "averageScore": round1(average),
                "progress": average / 100.0,
                "weakCount": weak_count,
                "weak": weak,
            })
        })
        .collect();
    let infeasible: Vec<String> = evaluation
        .characters
        .iter()
        .filter_map(|completion| match &completion.status {
            CompletionStatus::Infeasible { reason } => Some(format!(
                "{}（{}）",
                key_character_name(data, &completion.character_key),
                reason_text(reason)
            )),
            CompletionStatus::Solved | CompletionStatus::Cancelled => None,
        })
        .collect();
    let infeasible_summary = if infeasible.is_empty() {
        None
    } else if solved.is_empty() && !evaluation.cancelled {
        Some(format!("无可行解：{}", infeasible.join("、")))
    } else {
        Some(format!("部分角色无可行解：{}", infeasible.join("、")))
    };
    let conflicts: Vec<Value> = evaluation
        .conflicts
        .iter()
        .map(|conflict| {
            let first = target_character(&conflict.first_target_id);
            let second = target_character(&conflict.second_target_id);
            json!({
                "firstTargetId": conflict.first_target_id,
                "secondTargetId": conflict.second_target_id,
                "text": format!("{} 与 {} 共用 {} 件圣遗物", first, second, conflict.shared_artifact_ids.len()),
            })
        })
        .collect();
    json!({
        "cancelled": evaluation.cancelled,
        "baselineScore": round1(evaluation.baseline_score),
        "fiveStarArtifactCount": run.five_star_artifact_count,
        "totalWeightedRolls": round1(evaluation.total_weighted_rolls),
        "nodesExplored": evaluation.nodes_explored,
        "combinationsEvaluated": evaluation.combinations_evaluated,
        "policy": {
            "equipment": equipment_key(evaluation.policy.equipment),
            "equipmentLabel": equipment_label(evaluation.policy.equipment),
            "allocation": allocation_key(evaluation.policy.allocation),
            "allocationLabel": allocation_label(evaluation.policy.allocation),
        },
        "objective": objective_key(evaluation.objective),
        "objectiveLabel": objective_label(evaluation.objective),
        "slotCompletion": slot_completion,
        "infeasibleSummary": infeasible_summary,
        "conflicts": conflicts,
        "characters": rows,
    })
}

fn parse_set_key(value: Option<&str>, label: &str) -> Result<String, String> {
    let value = value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("请选择{label}"))?;
    ArtifactSetKey::from_key(value).map_err(|_| format!("{label}无效"))?;
    Ok(value.to_owned())
}

fn parse_main_weights(request: &Value) -> Result<Vec<MainStatWeight>, String> {
    let array = request
        .get("mainStatWeights")
        .and_then(Value::as_array)
        .ok_or_else(|| "部位主词条设置无效".to_owned())?;
    let mut weights = Vec::with_capacity(array.len());
    for item in array {
        let slot = item
            .get("slot")
            .and_then(Value::as_str)
            .ok_or_else(|| "部位主词条设置无效".to_owned())
            .and_then(|raw| SlotKey::from_key(raw).map_err(|_| "部位主词条设置无效".to_owned()))?;
        let stat = item
            .get("stat")
            .and_then(Value::as_str)
            .ok_or_else(|| "部位主词条设置无效".to_owned())
            .and_then(|raw| StatKey::from_key(raw).map_err(|_| "部位主词条设置无效".to_owned()))?;
        let weight = item
            .get("weight")
            .and_then(Value::as_u64)
            .and_then(|value| u8::try_from(value).ok())
            .filter(|weight| *weight <= 100)
            .ok_or_else(|| "主词条权重需为 0 到 100 的整数".to_owned())?;
        if weight == 0 {
            continue;
        }
        weights.push(MainStatWeight { slot, stat, weight });
    }
    Ok(weights)
}

fn parse_substat_weights(request: &Value) -> Result<BTreeMap<StatKey, u8>, String> {
    let array = request
        .get("substatWeights")
        .and_then(Value::as_array)
        .ok_or_else(|| "副词条权重设置无效".to_owned())?;
    let mut weights = BTreeMap::new();
    for item in array {
        let stat = item
            .get("key")
            .and_then(Value::as_str)
            .ok_or_else(|| "副词条权重设置无效".to_owned())
            .and_then(|raw| StatKey::from_key(raw).map_err(|_| "副词条权重设置无效".to_owned()))?;
        if !is_substat_key(stat) {
            return Err("副词条权重设置无效".to_owned());
        }
        let weight = item
            .get("weight")
            .and_then(Value::as_u64)
            .and_then(|value| u8::try_from(value).ok())
            .filter(|weight| *weight <= 100)
            .ok_or_else(|| "副词条权重需为 0 到 100 的整数".to_owned())?;
        weights.insert(stat, weight);
    }
    Ok(weights)
}

fn parse_optional_number(request: &Value, key: &str) -> Result<Option<f64>, String> {
    match request.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_f64()
            .filter(|number| number.is_finite())
            .map(Some)
            .ok_or_else(|| "数值设置无效".to_owned()),
    }
}

fn apply_target_update(
    current: &artifact_engine::BuildTarget,
    request: &Value,
) -> Result<artifact_engine::BuildTarget, String> {
    let mut next = current.clone();
    if let Some(enabled) = request.get("enabled").and_then(Value::as_bool) {
        next.enabled = enabled;
    }
    if let Some(kind) = request.get("setKind").and_then(Value::as_str) {
        next.set_constraint = match kind {
            "any" => SetConstraint::Any,
            "fourPiece" => SetConstraint::FourPiece {
                set_key: ArtifactSetKey::from_key(&parse_set_key(
                    request.get("setPrimary").and_then(Value::as_str),
                    "套装",
                )?)
                .map_err(|_| "套装无效".to_owned())?,
            },
            "twoPlusTwo" => {
                let first = parse_set_key(
                    request.get("setPrimary").and_then(Value::as_str),
                    "第一套装",
                )?;
                let second = parse_set_key(
                    request.get("setSecondary").and_then(Value::as_str),
                    "第二套装",
                )?;
                if first == second {
                    return Err("请选择两个不同的套装".to_owned());
                }
                SetConstraint::TwoPlusTwo {
                    first: ArtifactSetKey::from_key(&first).map_err(|_| "套装无效".to_owned())?,
                    second: ArtifactSetKey::from_key(&second).map_err(|_| "套装无效".to_owned())?,
                }
            }
            _ => return Err("套装条件无效".to_owned()),
        };
    }
    if request.get("mainStatWeights").is_some() {
        next.main_stat_weights = parse_main_weights(request)?;
    }
    if request.get("substatWeights").is_some() {
        next.substat_weights = parse_substat_weights(request)?;
    }
    if request.get("critRateCap").is_some() {
        next.crit_rate_cap = parse_optional_number(request, "critRateCap")?;
    }
    if request.get("energyRechargeMin").is_some() {
        next.energy_recharge_min = parse_optional_number(request, "energyRechargeMin")?;
    }
    if let Some(cap) = next.crit_rate_cap
        && (!cap.is_finite() || !(0.0..=100.0).contains(&cap))
    {
        return Err("暴击率上限需为 0 到 100 的数值".to_owned());
    }
    if let Some(minimum) = next.energy_recharge_min
        && (!minimum.is_finite() || minimum < 0.0)
    {
        return Err("元素充能下限不能小于 0".to_owned());
    }
    next.validate()
        .map_err(|_| "配装目标无效，请检查套装、主词条与副词条权重".to_owned())?;
    Ok(next)
}

/// Adds one roster character's default template as a saved build target.
pub(crate) fn add_target(
    db: &LocalDb,
    uid: &str,
    data: Option<&Data>,
    identity: &str,
) -> Result<Notice, String> {
    let Some(data) = data else {
        return Err("游戏资料包暂不可用，无法读取默认配装模板".to_owned());
    };
    let Some(character) = roster::load(db, uid).ok().flatten().and_then(|roster| {
        roster
            .characters
            .into_iter()
            .find(|character| roster_identity(character) == identity)
    }) else {
        return Err("未找到对应的已拥有角色".to_owned());
    };
    let character_key =
        CharacterKey::from_key(&character.key).map_err(|_| "角色配装目标无效".to_owned())?;
    let existing = saved_targets(db, uid)?;
    if existing
        .iter()
        .any(|target| target.character_key == character_key)
    {
        return Err("该角色已存在配装目标".to_owned());
    }
    let mut templates = default_targets_for(data.catalog(), &character_key, None)
        .map_err(|error| format!("无法读取默认配装模板：{error}"))?;
    let Some(mut target) = templates.first_mut().cloned() else {
        return Err("无法读取默认配装模板".to_owned());
    };
    let mut candidate_id = target.target_id.clone();
    let existing_ids: std::collections::BTreeSet<&str> = existing
        .iter()
        .map(|item| item.target_id.as_str())
        .collect();
    if existing_ids.contains(candidate_id.as_str()) {
        let mut suffix = 2_u32;
        loop {
            let next = format!("{candidate_id}-{suffix}");
            if !existing_ids.contains(next.as_str()) {
                candidate_id = next;
                break;
            }
            suffix = suffix.saturating_add(1);
        }
    }
    target.target_id = candidate_id;
    target.enabled = true;
    target.priority = existing
        .iter()
        .map(|item| item.priority)
        .max()
        .unwrap_or(0)
        .saturating_add(10);
    store::save_build_target(db, uid, &target)?;
    let name = character_name(Some(data), &character.key);
    Ok(Notice::success(format!("已添加{name}的配装目标")))
}

/// Applies one target editor update and persists it.
pub(crate) fn update_target(db: &LocalDb, uid: &str, request: &Value) -> Result<Notice, String> {
    let target_id = request
        .get("targetId")
        .and_then(Value::as_str)
        .ok_or_else(|| "未指定配装目标".to_owned())?;
    let current =
        store::load_build_target(db, uid, target_id)?.ok_or_else(|| "配装目标不存在".to_owned())?;
    let next = apply_target_update(&current, request)?;
    store::save_build_target(db, uid, &next)?;
    Ok(Notice::success("已保存配装目标"))
}

/// Toggles whether one target participates in optimization runs.
pub(crate) fn set_target_enabled(
    db: &LocalDb,
    uid: &str,
    target_id: &str,
    enabled: bool,
) -> Result<Notice, String> {
    let mut target =
        store::load_build_target(db, uid, target_id)?.ok_or_else(|| "配装目标不存在".to_owned())?;
    target.enabled = enabled;
    store::save_build_target(db, uid, &target)?;
    Ok(Notice::success(if enabled {
        "已启用配装目标"
    } else {
        "已停用配装目标"
    }))
}

/// Moves one target up or down in priority order and renumbers priorities.
pub(crate) fn move_target(
    db: &LocalDb,
    uid: &str,
    target_id: &str,
    direction: &str,
) -> Result<Notice, String> {
    let mut targets = saved_targets(db, uid)?;
    let Some(index) = targets
        .iter()
        .position(|target| target.target_id == target_id)
    else {
        return Err("配装目标不存在".to_owned());
    };
    let next_index = match direction {
        "up" if index > 0 => index - 1,
        "down" if index + 1 < targets.len() => index + 1,
        "up" | "down" => return Ok(Notice::info("配装目标顺序未变化")),
        _ => return Err("配装目标移动方向无效".to_owned()),
    };
    targets.swap(index, next_index);
    for (position, target) in targets.iter_mut().enumerate() {
        let priority = u32::try_from(position)
            .unwrap_or(u32::MAX)
            .saturating_add(1)
            .saturating_mul(10);
        if target.priority != priority {
            target.priority = priority;
            store::save_build_target(db, uid, target)?;
        }
    }
    Ok(Notice::success("已调整配装目标优先级"))
}

/// Deletes one target from the active UID.
pub(crate) fn delete_target(db: &LocalDb, uid: &str, target_id: &str) -> Result<Notice, String> {
    if !store::delete_build_target(db, uid, target_id)? {
        return Err("配装目标不存在".to_owned());
    }
    Ok(Notice::success("已删除配装目标"))
}

fn next_scenario_id(existing: &[ArtifactScenario]) -> String {
    let ids: std::collections::BTreeSet<&str> = existing
        .iter()
        .map(|scenario| scenario.scenario_id.as_str())
        .collect();
    let mut suffix = 1_u32;
    loop {
        let candidate = format!("scenario-{suffix}");
        if !ids.contains(candidate.as_str()) {
            return candidate;
        }
        suffix = suffix.saturating_add(1);
    }
}

fn parse_policy(request: &Value, fallback: ScenarioPolicy) -> Result<ScenarioPolicy, String> {
    let policy = ScenarioPolicy {
        equipment: parse_equipment(
            request.get("equipment").and_then(Value::as_str),
            fallback.equipment,
        ),
        allocation: parse_allocation(
            request.get("allocation").and_then(Value::as_str),
            fallback.allocation,
        ),
    };
    policy
        .validate()
        .map_err(|error| format!("场景策略无效：{error}"))?;
    Ok(policy)
}

/// Creates one simultaneous-use scenario and returns its configured policy.
pub(crate) fn add_scenario(db: &LocalDb, uid: &str, request: &Value) -> Result<Notice, String> {
    let name = request
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "请输入场景名称".to_owned())?;
    let existing = store::list_scenarios(db, uid)?;
    let scenario = ArtifactScenario {
        scenario_id: next_scenario_id(&existing),
        name: name.to_owned(),
        policy: parse_policy(request, ScenarioPolicy::default())?,
    };
    scenario
        .validate()
        .map_err(|error| format!("场景设置无效：{error}"))?;
    store::save_scenario(db, uid, &scenario)?;
    Ok(Notice::success("已添加同时使用场景"))
}

/// Updates one simultaneous-use scenario's name and policy.
pub(crate) fn update_scenario(db: &LocalDb, uid: &str, request: &Value) -> Result<Notice, String> {
    let scenario_id = request
        .get("scenarioId")
        .and_then(Value::as_str)
        .ok_or_else(|| "未指定同时使用场景".to_owned())?;
    let current = store::load_scenario(db, uid, scenario_id)?
        .ok_or_else(|| "同时使用场景不存在".to_owned())?;
    let name = request
        .get("name")
        .and_then(Value::as_str)
        .map_or_else(|| current.name.clone(), |value| value.trim().to_owned());
    if name.is_empty() {
        return Err("请输入场景名称".to_owned());
    }
    let scenario = ArtifactScenario {
        scenario_id: current.scenario_id,
        name,
        policy: parse_policy(request, current.policy)?,
    };
    scenario
        .validate()
        .map_err(|error| format!("场景设置无效：{error}"))?;
    store::save_scenario(db, uid, &scenario)?;
    Ok(Notice::success("已保存同时使用场景"))
}

/// Deletes one simultaneous-use scenario.
pub(crate) fn delete_scenario(
    db: &LocalDb,
    uid: &str,
    scenario_id: &str,
) -> Result<Notice, String> {
    if !store::delete_scenario(db, uid, scenario_id)? {
        return Err("同时使用场景不存在".to_owned());
    }
    Ok(Notice::success("已删除同时使用场景"))
}

fn parse_request_u32(request: &Value, key: &str) -> Result<Option<u32>, String> {
    match request.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .and_then(|number| u32::try_from(number).ok())
            .map(Some)
            .ok_or_else(|| "数值设置无效".to_owned()),
    }
}

enum BudgetUpdate {
    Absent,
    Auto,
    Manual(u32),
}

fn parse_budget_update(request: &Value, key: &str) -> Result<BudgetUpdate, String> {
    match request.get(key) {
        None => Ok(BudgetUpdate::Absent),
        Some(Value::Null) => Ok(BudgetUpdate::Auto),
        Some(value) => value
            .as_u64()
            .and_then(|number| u32::try_from(number).ok())
            .map(BudgetUpdate::Manual)
            .ok_or_else(|| "数值设置无效".to_owned()),
    }
}

fn compute_resource_report(
    db: &LocalDb,
    uid: &str,
    target_id: &str,
    only_initial_four: bool,
) -> Result<ResourceReport, String> {
    let target =
        store::load_build_target(db, uid, target_id)?.ok_or_else(|| "配装目标不存在".to_owned())?;
    let captured =
        store::latest_artifacts(db, uid)?.ok_or_else(|| "暂无包含圣遗物的背包快照".to_owned())?;
    let resource_state = store::load_resource_state(db, uid)?;
    let engine = ResourceEngine::baseline().map_err(|error| format!("无法载入评分表：{error}"))?;
    let elixir_plan = engine
        .plan_elixir(&captured.artifacts, &target)
        .map_err(|error| format!("无法计算祝圣之霜推荐：{error}"))?;
    let dust_plan = engine
        .plan_dust(
            &captured.artifacts,
            &target,
            resource_state.enlightenment_progress,
            resource_state.enlightenment_stage,
            only_initial_four,
        )
        .map_err(|error| format!("无法计算启圣之尘推荐：{error}"))?;
    Ok(ResourceReport {
        uid: uid.to_owned(),
        target_id: target_id.to_owned(),
        only_initial_four,
        elixir_plan,
        dust_plan,
    })
}

fn apply_resource_report(
    state: &mut PlannerUiState,
    uid: &str,
    target_id: Option<&str>,
    only_initial_four: bool,
    result: Result<ResourceReport, String>,
) -> Result<(), String> {
    state.uid = Some(uid.to_owned());
    state.resource.only_initial_four = only_initial_four;
    if let Some(target_id) = target_id {
        state.resource.target_id = Some(target_id.to_owned());
    }
    match result {
        Ok(report) => {
            state.resource.error = None;
            state.resource.report = Some(report);
            Ok(())
        }
        Err(error) => {
            state.resource.report = None;
            state.resource.error = Some(error.clone());
            Err(error)
        }
    }
}

/// Records one resource action failure on the transient resource state.
pub(crate) fn store_resource_error(state: &mut PlannerUiState, uid: &str, error: String) {
    state.uid = Some(uid.to_owned());
    state.resource.error = Some(error);
}

/// Recomputes the immediate elixir and dust plans for one target selection.
pub(crate) fn refresh_resource(
    db: &LocalDb,
    state: &mut PlannerUiState,
    uid: &str,
    request: &Value,
) -> Result<(), String> {
    let target_id = request
        .get("targetId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "请选择配装目标".to_owned())?;
    let only_initial_four = request
        .get("onlyInitialFour")
        .and_then(Value::as_bool)
        .unwrap_or(state.resource.only_initial_four);
    let result = compute_resource_report(db, uid, target_id, only_initial_four);
    apply_resource_report(state, uid, Some(target_id), only_initial_four, result)
}

/// Persists resource budgets, progress calibration and farming assumptions.
pub(crate) fn save_resource(
    db: &LocalDb,
    state: &mut PlannerUiState,
    uid: &str,
    request: &Value,
) -> Result<Notice, String> {
    let mut config = store::load_resource_state(db, uid)?;
    match parse_budget_update(request, "elixirBudget")? {
        BudgetUpdate::Absent => {}
        BudgetUpdate::Auto => config.elixir_budget = None,
        BudgetUpdate::Manual(value) => config.elixir_budget = Some(value),
    }
    match parse_budget_update(request, "dustBudget")? {
        BudgetUpdate::Absent => {}
        BudgetUpdate::Auto => config.dust_budget = None,
        BudgetUpdate::Manual(value) => config.dust_budget = Some(value),
    }
    if let Some(progress) = parse_request_u32(request, "progress")? {
        config.enlightenment_progress =
            u8::try_from(progress).map_err(|_| "圣言解明进度需为 0 到 5".to_owned())?;
    }
    if let Some(stage) = parse_request_u32(request, "stage")? {
        config.enlightenment_stage =
            u8::try_from(stage).map_err(|_| "保底节点需为 0 到 2".to_owned())?;
    }
    if let Some(days) = parse_request_u32(request, "days")? {
        config.planning_days = days;
    }
    if let Some(daily_resin) = parse_request_u32(request, "dailyResin")? {
        config.daily_resin = daily_resin;
    }
    if let Some(resin_per_run) = parse_request_u32(request, "resinPerRun")? {
        config.resin_per_run = resin_per_run;
    }
    config
        .validate()
        .map_err(|_| "霜尘规划设置无效，请检查预算、进度与刷取参数".to_owned())?;
    store::save_resource_state(db, uid, &config)?;
    let only_initial_four = request
        .get("onlyInitialFour")
        .and_then(Value::as_bool)
        .unwrap_or(state.resource.only_initial_four);
    let target_id = request
        .get("targetId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let result = if let Some(target_id) = target_id.as_deref() {
        compute_resource_report(db, uid, target_id, only_initial_four)
    } else {
        Err("请选择配装目标".to_owned())
    };
    if let Err(error) =
        apply_resource_report(state, uid, target_id.as_deref(), only_initial_four, result)
    {
        if target_id.is_some() {
            return Ok(Notice::success("已保存霜尘规划设置"));
        }
        state.resource.target_id = None;
        state.resource.error = Some(error);
    }
    Ok(Notice::success("已保存霜尘规划设置"))
}

/// Request values needed to start one background long-horizon comparison.
pub(crate) struct ResourceLongRequest {
    pub(crate) uid: String,
    pub(crate) inventory: Vec<Artifact>,
    pub(crate) target: artifact_engine::BuildTarget,
    pub(crate) farm: FarmRequest,
}

/// Builds a validated long-horizon comparison request and persists its assumptions.
pub(crate) fn prepare_resource_long(
    db: &LocalDb,
    state: &mut PlannerUiState,
    uid: &str,
    request: &Value,
) -> Result<ResourceLongRequest, String> {
    let target_id = request
        .get("targetId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "请选择配装目标".to_owned())?;
    let target =
        store::load_build_target(db, uid, target_id)?.ok_or_else(|| "配装目标不存在".to_owned())?;
    let captured =
        store::latest_artifacts(db, uid)?.ok_or_else(|| "暂无包含圣遗物的背包快照".to_owned())?;
    let mut config = store::load_resource_state(db, uid)?;
    if let Some(progress) = parse_request_u32(request, "progress")? {
        config.enlightenment_progress =
            u8::try_from(progress).map_err(|_| "圣言解明进度需为 0 到 5".to_owned())?;
    }
    if let Some(stage) = parse_request_u32(request, "stage")? {
        config.enlightenment_stage =
            u8::try_from(stage).map_err(|_| "保底节点需为 0 到 2".to_owned())?;
    }
    if let Some(days) = parse_request_u32(request, "days")? {
        config.planning_days = days;
    }
    if let Some(daily_resin) = parse_request_u32(request, "dailyResin")? {
        config.daily_resin = daily_resin;
    }
    if let Some(resin_per_run) = parse_request_u32(request, "resinPerRun")? {
        config.resin_per_run = resin_per_run;
    }
    config
        .validate()
        .map_err(|_| "长期刷本参数无效，请检查刷取天数与日均树脂".to_owned())?;
    store::save_resource_state(db, uid, &config)?;
    let only_initial_four = request
        .get("onlyInitialFour")
        .and_then(Value::as_bool)
        .unwrap_or(state.resource.only_initial_four);
    state.resource.only_initial_four = only_initial_four;
    let seed = request
        .get("seed")
        .and_then(Value::as_u64)
        .unwrap_or(FARM_DEFAULT_SEED);
    let trials = parse_request_u32(request, "trials")?.unwrap_or(FARM_DEFAULT_TRIALS);
    let farm = FarmRequest {
        days: config.planning_days,
        daily_resin: config.daily_resin,
        resin_per_run: config.resin_per_run,
        seed,
        trials,
        enlightenment_progress: config.enlightenment_progress,
        enlightenment_stage: config.enlightenment_stage,
        only_initial_four,
    };
    farm.validate()
        .map_err(|_| "长期刷本参数无效，请检查刷取天数与日均树脂".to_owned())?;
    Ok(ResourceLongRequest {
        uid: uid.to_owned(),
        inventory: captured.artifacts,
        target,
        farm,
    })
}

/// Marks the start of one background long-horizon resource comparison.
pub(crate) fn begin_resource_long(
    state: &mut PlannerUiState,
    uid: &str,
    target_id: Option<&str>,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU64>,
) {
    state.uid = Some(uid.to_owned());
    if let Some(target_id) = target_id {
        state.resource.target_id = Some(target_id.to_owned());
    }
    state.resource.long_run = None;
    state.resource.long_error = None;
    state.resource.cancel = Some(cancel);
    state.resource.long_progress = Some(progress);
}

/// Stores one completed long-horizon comparison and returns its projection data.
pub(crate) fn store_resource_long(state: &mut PlannerUiState, uid: &str, plan: FarmPlan) {
    state.uid = Some(uid.to_owned());
    state.resource.long_run = Some(ResourceLongRun {
        uid: uid.to_owned(),
        plan,
    });
    state.resource.cancel = None;
    state.resource.long_error = None;
    if let Some(progress) = &state.resource.long_progress {
        progress.store(1.0_f64.to_bits(), Ordering::Relaxed);
    }
}

/// Records a failed long-horizon comparison.
pub(crate) fn store_resource_long_error(state: &mut PlannerUiState, uid: &str, error: String) {
    state.uid = Some(uid.to_owned());
    state.resource.long_run = None;
    state.resource.cancel = None;
    state.resource.long_error = Some(error);
}

/// Returns lightweight progress for the active long-horizon comparison.
pub(crate) fn resource_progress_json(state: &PlannerUiState) -> Value {
    let active = state.resource.long_run.is_none() && state.resource.cancel.is_some();
    let fraction = state
        .resource
        .long_progress
        .as_ref()
        .map_or(0.0, |progress| {
            let stored = progress.load(Ordering::Relaxed);
            f64::from_bits(stored).clamp(0.0, 1.0)
        });
    json!({
        "active": active,
        "progress": fraction,
    })
}

/// Runs the waterfall evaluation off the UI thread with cooperative cancellation.
pub(crate) fn evaluate_blocking(
    inventory: &[Artifact],
    targets: &[artifact_engine::BuildTarget],
    scenarios: &[OptimizationScenario],
    policy: ScenarioPolicy,
    objective: OptimizationObjective,
    cancel: &Arc<AtomicBool>,
) -> Result<WaterfallEvaluation, String> {
    let engine =
        EvaluationEngine::baseline().map_err(|error| format!("无法载入评分表：{error}"))?;
    let config = EvaluationConfig {
        policy,
        objective,
        scenarios: scenarios.to_vec(),
        ..EvaluationConfig::default()
    };
    let control = SolveControl::new().with_cancel(cancel.as_ref());
    engine
        .evaluate(inventory, targets, &config, &control)
        .map_err(|error| format!("配装优化失败：{error}"))
}

/// Request values needed to start one background optimization run.
pub(crate) struct RunRequest {
    pub(crate) uid: String,
    pub(crate) inventory: Vec<Artifact>,
    pub(crate) targets: Vec<artifact_engine::BuildTarget>,
    pub(crate) scenarios: Vec<OptimizationScenario>,
    pub(crate) policy: ScenarioPolicy,
    pub(crate) objective: OptimizationObjective,
    pub(crate) artifact_levels: BTreeMap<String, (u8, u8)>,
}

/// Builds a validated run request from the active UID's saved configuration.
pub(crate) fn prepare_run(db: &LocalDb, uid: &str, request: &Value) -> Result<RunRequest, String> {
    let captured =
        store::latest_artifacts(db, uid)?.ok_or_else(|| "暂无包含圣遗物的背包快照".to_owned())?;
    let all_targets = saved_targets(db, uid)?;
    let targets: Vec<artifact_engine::BuildTarget> = all_targets
        .into_iter()
        .filter(|target| target.enabled)
        .collect();
    if targets.is_empty() {
        return Err("请先启用至少一个配装目标".to_owned());
    }
    let saved_scenarios = store::list_scenarios(db, uid)?;
    let selected_scenario = request
        .get("selectedScenarioId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .and_then(|id| {
            saved_scenarios
                .iter()
                .find(|scenario| scenario.scenario_id == id)
        });
    let fallback_policy =
        selected_scenario.map_or_else(ScenarioPolicy::default, |scenario| scenario.policy);
    let policy = parse_policy(request, fallback_policy)?;
    let objective = parse_objective(request.get("objective").and_then(Value::as_str));
    let scenarios = selected_scenario.map_or_else(Vec::new, |scenario| {
        vec![OptimizationScenario {
            scenario_id: scenario.scenario_id.clone(),
            demand_ids: targets
                .iter()
                .map(|target| target.target_id.clone())
                .collect(),
        }]
    });
    let artifact_levels = captured
        .artifacts
        .iter()
        .map(|artifact| {
            (
                artifact.id.as_str().to_owned(),
                (artifact.rarity, artifact.level),
            )
        })
        .collect();
    Ok(RunRequest {
        uid: uid.to_owned(),
        inventory: captured.artifacts,
        targets,
        scenarios,
        policy,
        objective,
        artifact_levels,
    })
}

/// Marks the start of one background optimization run and clears stale messages.
pub(crate) fn begin_run(state: &mut PlannerUiState, uid: &str, cancel: Arc<AtomicBool>) {
    state.uid = Some(uid.to_owned());
    state.cancel = Some(cancel);
    state.error = None;
    state.save_confirm = None;
    state.notice = None;
}

/// Applies one save/configuration action result to the shared planner state.
pub(crate) fn apply_action_result(
    state: &mut PlannerUiState,
    uid: Option<&str>,
    result: Result<Notice, String>,
    clear_result: bool,
) {
    if let Some(uid) = uid {
        state.uid = Some(uid.to_owned());
    }
    match result {
        Ok(notice) => {
            state.error = None;
            state.notice = Some(notice);
            if clear_result {
                state.run = None;
                state.save_confirm = None;
            }
        }
        Err(error) if error.is_empty() => {
            state.error = None;
            state.notice = None;
        }
        Err(error) => {
            state.error = None;
            state.notice = Some(danger(error));
        }
    }
}

/// Stores one completed evaluation run on the bridge state and returns its projection.
pub(crate) fn store_run(
    state: &mut PlannerUiState,
    uid: &str,
    artifact_levels: BTreeMap<String, (u8, u8)>,
    evaluation: WaterfallEvaluation,
) {
    state.uid = Some(uid.to_owned());
    let five_star_artifact_count = artifact_levels
        .values()
        .filter(|(rarity, _)| *rarity >= 5)
        .count();
    state.run = Some(PlannerRun {
        uid: uid.to_owned(),
        evaluation,
        artifact_levels,
        five_star_artifact_count,
    });
    state.cancel = None;
    state.error = None;
    state.save_confirm = None;
    state.notice = None;
}

/// Runs blocking work off the UI thread, reusing the runtime when one exists.
pub(crate) async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        return handle
            .spawn_blocking(work)
            .await
            .map_err(|error| format!("后台配装任务失败：{error}"));
    }
    let (sender, receiver) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("genshin-go-artifact-planner".into())
        .spawn(move || {
            let _ = sender.send(work());
        })
        .map_err(|error| format!("无法启动后台配装任务：{error}"))?;
    receiver
        .await
        .map_err(|error| format!("后台配装任务中断：{error}"))
}

/// Records a failed background run and clears any stale result.
pub(crate) fn store_run_error(state: &mut PlannerUiState, uid: &str, error: String) {
    state.uid = Some(uid.to_owned());
    state.run = None;
    state.cancel = None;
    state.error = Some(error);
    state.save_confirm = None;
}

enum SavePreparation {
    Saved(PresetDraft),
    Confirm(SaveConfirm),
}

fn hint_lines(hints: &[PresetDraftHint], data: Option<&Data>) -> (Vec<String>, bool) {
    let mut lines = Vec::new();
    let mut shared = false;
    for hint in hints {
        match hint {
            PresetDraftHint::MissingSlot { .. } | PresetDraftHint::MissingArtifact { .. } => {}
            PresetDraftHint::BorrowedArtifact { slot, owner } => {
                let owner = CharacterKey::from_key(owner).map_or_else(
                    |_| "其他角色".to_owned(),
                    |key| key_character_name(data, &key),
                );
                lines.push(format!("{}借用了{}的圣遗物", slot.label(), owner));
            }
            PresetDraftHint::SharedWithPreset {
                slot,
                preset_name,
                character_name,
                ..
            } => {
                shared = true;
                lines.push(format!(
                    "{}与预设「{}」（{}）共用同一件圣遗物",
                    slot.label(),
                    preset_name,
                    character_name
                ));
            }
        }
    }
    (lines, shared)
}

fn conversion_from_completion(
    completion: &CharacterCompletion,
    run: &PlannerRun,
    target_guid: &str,
    warehouse: &[crate::inventory::ArtifactEntry],
    existing_presets: &[presets::Preset],
) -> Result<PresetDraftConversion, String> {
    let assignments: Vec<SlotAssignment> = completion
        .slots
        .iter()
        .filter_map(|slot| {
            let artifact_id = slot.artifact_id.as_ref()?;
            let set_key = slot.set_key.clone()?;
            let main_stat = slot.main_stat?;
            let (rarity, level) = run
                .artifact_levels
                .get(artifact_id.as_str())
                .copied()
                .unwrap_or((5, 20));
            Some(SlotAssignment {
                slot: slot.slot,
                artifact_id: artifact_id.clone(),
                set_key,
                rarity,
                level,
                main_stat,
                borrowed_from: slot.borrowed_from.clone(),
                main_stat_match: 1.0,
                weighted_rolls: slot.weighted_rolls,
                normalized_score: slot.normalized_score,
            })
        })
        .collect();
    convert_assignments(&assignments, target_guid, warehouse, existing_presets)
}

fn prepare_save(
    db: &LocalDb,
    uid: &str,
    data: Option<&Data>,
    run: &PlannerRun,
    target_id: &str,
) -> Result<SavePreparation, String> {
    let completion = run
        .evaluation
        .characters
        .iter()
        .find(|completion| completion.target_id == target_id)
        .ok_or_else(|| "未找到该角色的优化结果".to_owned())?;
    if !matches!(completion.status, CompletionStatus::Solved) {
        return Err("该角色没有可保存的配装方案".to_owned());
    }
    let Some(roster) = roster::load(db, uid)? else {
        return Err("未找到该角色的已拥有角色记录".to_owned());
    };
    let child = roster
        .characters
        .iter()
        .find(|character| character.key == completion.character_key.as_str())
        .ok_or_else(|| "未找到该角色的已拥有角色记录".to_owned())?;
    let character_guid = roster_identity(child);
    let config_id = child.config_id.clone().unwrap_or_else(|| child.key.clone());
    let display_name = character_name(data, &child.key);
    let name = default_preset_name(&display_name, &completion.purpose);
    let warehouse = artifact_warehouse(db, uid)?;
    let all_presets = presets::list_presets(db, uid)?;
    let existing_same = all_presets
        .iter()
        .find(|preset| preset.character_guid == character_guid && preset.name == name)
        .cloned();
    let others: Vec<presets::Preset> = all_presets
        .iter()
        .filter(|preset| {
            existing_same
                .as_ref()
                .is_none_or(|same| preset.id != same.id)
        })
        .cloned()
        .collect();
    let conversion =
        conversion_from_completion(completion, run, &character_guid, &warehouse, &others)?;
    if conversion.has_missing() {
        return Err("优化方案中有圣遗物不在当前背包快照中，无法保存预设".to_owned());
    }
    let draft = preset_draft_from_conversion(
        &conversion,
        PresetDraftMetadata {
            uid,
            character_guid: &character_guid,
            config_id: &config_id,
            character_name: &display_name,
            name: &name,
        },
    )?;
    let (lines, shared) = hint_lines(&conversion.hints, data);
    if existing_same.is_none() && !shared {
        return Ok(SavePreparation::Saved(draft));
    }
    let existing_preset_id = existing_same.as_ref().map(|preset| preset.id);
    let (title, description, confirm_label) = if let Some(existing) = existing_same {
        let title = format!("覆盖已有圣遗物预设「{}」？", existing.name);
        let description = format!(
            "UID {uid} · 角色 {display_name}。保存后将替换该预设的部位绑定，不会改变游戏内当前装备。"
        );
        (title, description, "覆盖保存".to_owned())
        // shared conflict lines may also be attached below.
    } else {
        (
            "保存的配装与其他预设共用圣遗物？".to_owned(),
            format!(
                "UID {uid} · 角色 {display_name}。将新建预设「{name}」，不会改变其他预设与游戏内装备。"
            ),
            "仍然保存".to_owned(),
        )
    };
    Ok(SavePreparation::Confirm(SaveConfirm {
        draft,
        existing_preset_id,
        title,
        description,
        confirm_label,
        lines,
    }))
}

fn persist_preset(
    db: &LocalDb,
    uid: &str,
    draft: &PresetDraft,
    existing_id: Option<i64>,
) -> Result<Notice, String> {
    if let Some(preset_id) = existing_id {
        presets::update_preset(db, uid, preset_id, &draft.name, &draft.slots)?;
        Ok(Notice::success(format!(
            "已更新圣遗物预设「{}」",
            draft.name
        )))
    } else {
        presets::save_preset(db, draft)?;
        Ok(Notice::success(format!(
            "已保存为圣遗物预设「{}」",
            draft.name
        )))
    }
}

/// Saves or updates one solved character build as an offline preset, requesting
/// confirmation first when an existing preset would be overwritten or shared.
pub(crate) fn save_preset(
    db: &LocalDb,
    state: &mut PlannerUiState,
    uid: &str,
    data: Option<&Data>,
    request: &Value,
) -> Result<Notice, String> {
    let target_id = request
        .get("targetId")
        .and_then(Value::as_str)
        .ok_or_else(|| "未指定要保存的角色方案".to_owned())?;
    let run = state
        .run
        .as_ref()
        .filter(|run| run.uid == uid)
        .ok_or_else(|| "没有可保存的优化结果".to_owned())?;
    match prepare_save(db, uid, data, run, target_id)? {
        SavePreparation::Saved(draft) => {
            let notice = persist_preset(db, uid, &draft, None)?;
            state.save_confirm = None;
            Ok(notice)
        }
        SavePreparation::Confirm(confirm) => {
            state.save_confirm = Some(confirm);
            Err(String::new())
        }
    }
}

/// Confirms and applies the pending preset save or overwrite.
pub(crate) fn confirm_save(
    db: &LocalDb,
    state: &mut PlannerUiState,
    uid: &str,
) -> Result<Notice, String> {
    let confirm = state
        .save_confirm
        .take()
        .filter(|confirm| confirm.draft.uid == uid)
        .ok_or_else(|| "没有待确认的预设保存".to_owned())?;
    persist_preset(db, uid, &confirm.draft, confirm.existing_preset_id)
}

/// Dismisses a pending preset save confirmation.
pub(crate) fn cancel_save(state: &mut PlannerUiState) {
    state.save_confirm = None;
}

#[cfg(all(test, target_os = "windows"))]
#[expect(
    clippy::expect_used,
    reason = "planner fixtures fail fast with their context and cover the full action sequence"
)]
mod tests {
    use super::*;
    use artifact_engine::{ArtifactSetKey, EquipmentPolicy, StatKey};
    use genshin_go_core::inventory::archive::{Artifact as CapturedArtifact, Inventory, Substat};
    use std::collections::BTreeMap;

    const UID: &str = "123450777";
    const UID_OTHER: &str = "123450888";

    fn data_pack() -> Data {
        Data::parse(include_bytes!("../../../assets/encyclopedia-v3.json"))
            .expect("encyclopedia data")
    }

    fn character(key: &str, guid: &str) -> Character {
        Character {
            guid: Some(guid.to_owned()),
            config_id: Some("10000005".to_owned()),
            key: key.to_owned(),
            element: Some("Anemo".to_owned()),
            level: 80,
            ascension: 5,
            constellation: 0,
            talent: roster::Talent {
                auto: 1,
                skill: 1,
                burst: 1,
            },
        }
    }

    fn target(target_id: &str, character_key: &str, priority: u32) -> artifact_engine::BuildTarget {
        let data = data_pack();
        let mut target = default_targets_for(
            data.catalog(),
            &CharacterKey::from_key(character_key).expect("character key"),
            None,
        )
        .expect("default target")
        .into_iter()
        .next()
        .expect("target");
        target_id.clone_into(&mut target.target_id);
        target.priority = priority;
        target.enabled = true;
        target.set_constraint = SetConstraint::Any;
        target.substat_weights = BTreeMap::from([
            (StatKey::CritRate, 100),
            (StatKey::CritDamage, 100),
            (StatKey::AtkPercent, 60),
        ]);
        target
    }

    fn seed_inventory(db: &LocalDb, uid: &str, with_circlet: bool) -> Result<(), String> {
        let stat = |key: &str, value: f64| Substat {
            key: key.to_owned(),
            value,
            initial_value: None,
            rolls: Vec::new(),
            extra: BTreeMap::new(),
        };
        let piece = |set: &str, slot: &str, main: &str, location: Option<&str>| CapturedArtifact {
            set_key: set.to_owned(),
            slot_key: slot.to_owned(),
            rarity: 5,
            main_stat_key: main.to_owned(),
            level: 20,
            substats: vec![stat("critRate_", 6.6), stat("critDMG_", 12.4)],
            unactivated_substats: Vec::new(),
            location: location.map(str::to_owned),
            lock: Some(false),
            extra: BTreeMap::new(),
        };
        let mut artifacts = vec![
            piece("EmblemOfSeveredFate", "flower", "hp", None),
            piece("EmblemOfSeveredFate", "plume", "atk", None),
            piece("EmblemOfSeveredFate", "sands", "atk_", None),
            piece("EmblemOfSeveredFate", "goblet", "pyro_dmg_", None),
            piece("EmblemOfSeveredFate", "circlet", "critRate_", None),
            piece("GladiatorsFinale", "flower", "hp", Some("HuTao")),
            piece("GladiatorsFinale", "plume", "atk", Some("HuTao")),
            piece("GladiatorsFinale", "sands", "atk_", Some("HuTao")),
            piece("GladiatorsFinale", "goblet", "pyro_dmg_", Some("HuTao")),
            piece("GladiatorsFinale", "circlet", "critRate_", Some("HuTao")),
            piece("EmblemOfSeveredFate", "plume", "atk", None),
            piece("EmblemOfSeveredFate", "sands", "atk_", None),
            piece("EmblemOfSeveredFate", "goblet", "pyro_dmg_", None),
        ];
        if !with_circlet {
            artifacts.retain(|artifact| artifact.slot_key != "circlet");
            artifacts.truncate(5);
        }
        let inventory = Inventory {
            weapons: Vec::new(),
            artifacts,
            materials: BTreeMap::from([("Mora".to_owned(), 1)]),
        };
        crate::inventory::save_captured_inventory(db, uid, &inventory, 1_760_000_000_000)?;
        Ok(())
    }

    fn seed_roster(db: &LocalDb, uid: &str) -> Result<(), String> {
        crate::roster::save_captured(
            db,
            uid,
            &[character("HuTao", "1001"), character("Yelan", "1002")],
            1_760_000_000_000,
            1_760_000_000_100,
        )?;
        Ok(())
    }

    fn evaluate_request(
        db: &LocalDb,
        uid: &str,
        request: &Value,
        cancel_first: bool,
    ) -> Result<WaterfallEvaluation, String> {
        let run = prepare_run(db, uid, request)?;
        let cancel = Arc::new(AtomicBool::new(cancel_first));
        evaluate_blocking(
            &run.inventory,
            &run.targets,
            &run.scenarios,
            run.policy,
            run.objective,
            &cancel,
        )
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one CRUD flow covers target edits, reordering and scenario persistence together"
    )]
    fn target_and_scenario_crud_priority_order_and_uid_isolation()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = crate::local_db::TempDb::with_uids("planner-targets", &[UID, UID_OTHER])?;
        let db = &*temp;
        let data = data_pack();
        seed_roster(db, UID)?;

        let added = add_target(db, UID, Some(&data), "1001")?;
        assert_eq!(added.message(), "已添加胡桃的配装目标");
        let first = saved_targets(db, UID)?;
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].priority, 10);
        assert!(first[0].enabled);

        add_target(db, UID, Some(&data), "1002")?;
        let both = saved_targets(db, UID)?;
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].character_key.as_str(), "HuTao");
        assert_eq!(both[1].character_key.as_str(), "Yelan");
        let second_id = both[1].target_id.clone();
        let first_id = both[0].target_id.clone();

        move_target(db, UID, &second_id, "up")?;
        let moved = saved_targets(db, UID)?;
        assert_eq!(moved[0].target_id, second_id);
        assert_eq!(moved[0].priority, 10);
        assert_eq!(moved[1].target_id, first_id);
        assert_eq!(moved[1].priority, 20);

        // Update the moved target with custom set constraint, substats and bounds.
        let update = json!({
            "targetId": second_id,
            "enabled": false,
            "setKind": "twoPlusTwo",
            "setPrimary": "EmblemOfSeveredFate",
            "setSecondary": "GladiatorsFinale",
            "mainStatWeights": [
                { "slot": "flower", "stat": "hp", "weight": 100 },
                { "slot": "plume", "stat": "atk", "weight": 100 },
                { "slot": "sands", "stat": "atk_", "weight": 100 },
                { "slot": "sands", "stat": "eleMas", "weight": 60 },
                { "slot": "goblet", "stat": "pyro_dmg_", "weight": 100 },
                { "slot": "circlet", "stat": "critRate_", "weight": 100 },
                { "slot": "circlet", "stat": "critDMG_", "weight": 100 }
            ],
            "substatWeights": [
                { "key": "critRate_", "weight": 100 },
                { "key": "critDMG_", "weight": 90 },
                { "key": "hp_", "weight": 0 }
            ],
            "critRateCap": 85.5,
            "energyRechargeMin": 120.0
        });
        update_target(db, UID, &update)?;
        let updated = store::load_build_target(db, UID, &second_id)?.expect("updated target");
        assert!(!updated.enabled);
        assert_eq!(
            updated.set_constraint,
            SetConstraint::TwoPlusTwo {
                first: ArtifactSetKey::from_key("EmblemOfSeveredFate")?,
                second: ArtifactSetKey::from_key("GladiatorsFinale")?,
            }
        );
        assert_eq!(updated.substat_weight(StatKey::CritDamage), 90);
        assert_eq!(updated.crit_rate_cap, Some(85.5));
        assert_eq!(updated.energy_recharge_min, Some(120.0));

        let bad = json!({ "targetId": second_id, "critRateCap": 120.0 });
        assert!(update_target(db, UID, &bad).is_err());
        set_target_enabled(db, UID, &second_id, true)?;
        assert!(
            store::load_build_target(db, UID, &second_id)?
                .expect("enabled")
                .enabled
        );

        let scenario = add_scenario(
            db,
            UID,
            &json!({
                "name": "深渊双队",
                "equipment": "borrow",
                "allocation": "independent"
            }),
        )?;
        assert_eq!(scenario.message(), "已添加同时使用场景");
        let scenarios = store::list_scenarios(db, UID)?;
        assert_eq!(scenarios.len(), 1);
        assert_eq!(scenarios[0].policy.equipment, EquipmentPolicy::Borrow);
        assert_eq!(
            scenarios[0].policy.allocation,
            AllocationPolicy::Independent
        );
        update_scenario(
            db,
            UID,
            &json!({
                "scenarioId": scenarios[0].scenario_id,
                "name": "双队同场",
                "equipment": "protected",
                "allocation": "priority"
            }),
        )?;
        let updated_scenario =
            store::load_scenario(db, UID, &scenarios[0].scenario_id)?.expect("scenario");
        assert_eq!(updated_scenario.name, "双队同场");
        assert_eq!(
            updated_scenario.policy.equipment,
            EquipmentPolicy::Protected
        );
        delete_scenario(db, UID, &scenarios[0].scenario_id)?;
        assert_eq!(store::list_scenarios(db, UID)?.len(), 0);

        assert_eq!(saved_targets(db, UID_OTHER)?.len(), 0);
        delete_target(db, UID, &second_id)?;
        assert_eq!(saved_targets(db, UID)?.len(), 1);
        assert!(delete_target(db, UID, &second_id).is_err());
        Ok(())
    }

    #[test]
    fn evaluation_projects_results_and_honors_cancellation()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = crate::local_db::TempDb::with_uids("planner-eval", &[UID])?;
        let db = &*temp;
        let data = data_pack();
        seed_roster(db, UID)?;
        seed_inventory(db, UID, true)?;
        let hu_tao = target("hutao", "HuTao", 10);
        store::save_build_target(db, UID, &hu_tao)?;
        let request = json!({
            "equipment": "borrow",
            "allocation": "priority",
            "objective": "weightedRolls"
        });

        let evaluation = evaluate_request(db, UID, &request, false)?;
        assert!(!evaluation.cancelled);
        assert_eq!(evaluation.characters.len(), 1);
        let mut state = PlannerUiState::default();
        let run_request = prepare_run(db, UID, &request)?;
        store_run(&mut state, UID, run_request.artifact_levels, evaluation);
        let snapshot = snapshot_json(Ok(db), Some(UID), Some(&data), &state);
        assert_eq!(snapshot["state"], "ready");
        assert_eq!(snapshot["hasSnapshot"], true);
        assert_eq!(snapshot["targets"].as_array().expect("targets").len(), 1);
        assert_eq!(snapshot["targets"][0]["icon"]["kind"], "character");
        assert_eq!(snapshot["targets"][0]["icon"]["key"], "HuTao");
        assert!(snapshot["targets"][0]["icon"]["rarity"].is_number());
        let result = snapshot["result"].clone();
        assert_eq!(result["characters"][0]["status"], "solved");
        assert_eq!(result["characters"][0]["icon"]["kind"], "character");
        assert_eq!(result["characters"][0]["icon"]["key"], "HuTao");
        assert!(result["characters"][0]["icon"]["rarity"].is_number());
        let slots = result["characters"][0]["slots"].as_array().expect("slots");
        assert_eq!(slots.len(), 5);
        for slot in slots {
            assert_eq!(slot["icon"]["kind"], "artifact");
            assert_eq!(slot["icon"]["slot"], slot["slot"]);
            assert!(slot["icon"]["rarity"].is_number());
            assert!(slot["icon"]["setKey"].is_string());
        }
        assert!(result["slotCompletion"].is_array());
        assert!(
            result["fiveStarArtifactCount"]
                .as_u64()
                .is_some_and(|count| count > 0)
        );
        assert_eq!(result["cancelled"], false);

        let cancelled = evaluate_request(db, UID, &request, true)?;
        assert!(cancelled.cancelled);
        let mut cancelled_state = PlannerUiState::default();
        let cancelled_request = prepare_run(db, UID, &request)?;
        store_run(
            &mut cancelled_state,
            UID,
            cancelled_request.artifact_levels,
            cancelled,
        );
        let snapshot = snapshot_json(Ok(db), Some(UID), Some(&data), &cancelled_state);
        assert_eq!(snapshot["result"]["cancelled"], true);
        Ok(())
    }

    #[test]
    fn evaluation_reports_infeasible_without_inventory_candidates()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = crate::local_db::TempDb::with_uids("planner-infeasible", &[UID])?;
        let db = &*temp;
        seed_inventory(db, UID, false)?;
        let hu_tao = target("hutao", "HuTao", 10);
        store::save_build_target(db, UID, &hu_tao)?;
        let request = json!({ "equipment": "borrow", "allocation": "priority" });
        let evaluation = evaluate_request(db, UID, &request, false)?;
        assert!(matches!(
            evaluation.characters[0].status,
            CompletionStatus::Infeasible { .. }
        ));
        let mut state = PlannerUiState::default();
        let run_request = prepare_run(db, UID, &request)?;
        store_run(&mut state, UID, run_request.artifact_levels, evaluation);
        let snapshot = snapshot_json(Ok(db), Some(UID), None, &state);
        assert!(snapshot["result"]["infeasibleSummary"].as_str().is_some());
        Ok(())
    }

    #[test]
    fn save_preset_confirms_overwrite_and_persists_offline_without_wear()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = crate::local_db::TempDb::with_uids("planner-save", &[UID])?;
        let db = &*temp;
        let data = data_pack();
        seed_roster(db, UID)?;
        seed_inventory(db, UID, true)?;
        let hu_tao = target("hutao", "HuTao", 10);
        store::save_build_target(db, UID, &hu_tao)?;
        let request = json!({ "equipment": "borrow", "allocation": "priority" });
        let run_request = prepare_run(db, UID, &request)?;
        let evaluation = evaluate_request(db, UID, &request, false)?;
        let mut state = PlannerUiState::default();
        store_run(&mut state, UID, run_request.artifact_levels, evaluation);

        let notice = save_preset(
            db,
            &mut state,
            UID,
            Some(&data),
            &json!({ "targetId": "hutao" }),
        )?;
        assert_eq!(notice.message(), "已保存为圣遗物预设「胡桃 · 主C配装」");
        let presets_after = presets::list_character_presets(db, UID, "1001")?;
        assert_eq!(presets_after.len(), 1);
        assert_eq!(presets_after[0].slots.len(), 5);
        assert!(state.save_confirm.is_none());

        // Saving again requires overwrite confirmation, then updates the same preset.
        let result = save_preset(
            db,
            &mut state,
            UID,
            Some(&data),
            &json!({ "targetId": "hutao" }),
        );
        assert!(result.is_err());
        let confirm = state.save_confirm.as_ref().expect("confirm");
        assert_eq!(confirm.existing_preset_id, Some(presets_after[0].id));
        assert!(confirm.title.contains("覆盖已有圣遗物预设"));
        let confirm_snapshot = snapshot_json(Ok(db), Some(UID), Some(&data), &state);
        assert_eq!(
            confirm_snapshot["saveConfirm"]["confirmTestId"],
            "planner-save-confirm"
        );
        let updated = confirm_save(db, &mut state, UID)?;
        assert_eq!(updated.message(), "已更新圣遗物预设「胡桃 · 主C配装」");
        assert_eq!(presets::list_character_presets(db, UID, "1001")?.len(), 1);

        // Shared binding with another character preset triggers confirmation.
        let other = presets::save_preset(
            db,
            &PresetDraft {
                uid: UID.to_owned(),
                character_guid: "2002".to_owned(),
                config_id: "10000005".to_owned(),
                character_name: "旅行者".to_owned(),
                name: "借用预设".to_owned(),
                slots: preset_slots_from_existing(db, UID, presets_after[0].id)?,
            },
        )?;
        assert!(other > 0);
        let result = save_preset(
            db,
            &mut state,
            UID,
            Some(&data),
            &json!({ "targetId": "hutao" }),
        );
        let _ = result;
        // The same-name preset still wins overwrite confirmation, while its lines report the sharing preset.
        let confirm = state.save_confirm.as_ref().expect("shared confirm");
        assert!(confirm.lines.iter().any(|line| line.contains("借用预设")));
        cancel_save(&mut state);
        assert!(state.save_confirm.is_none());
        Ok(())
    }

    fn preset_slots_from_existing(
        db: &LocalDb,
        uid: &str,
        preset_id: i64,
    ) -> Result<Vec<presets::PresetSlotBinding>, String> {
        let preset =
            presets::read_preset(db, uid, preset_id)?.ok_or_else(|| "missing preset".to_owned())?;
        Ok(preset.slots)
    }

    fn seed_resource_inventory(db: &LocalDb, uid: &str) -> Result<(), String> {
        let stat = |key: &str, value: f64, rolls: &[f64]| Substat {
            key: key.to_owned(),
            value,
            initial_value: rolls.first().copied(),
            rolls: rolls.to_vec(),
            extra: BTreeMap::new(),
        };
        let simple = |slot: &str, main: &str| CapturedArtifact {
            set_key: "EmblemOfSeveredFate".to_owned(),
            slot_key: slot.to_owned(),
            rarity: 5,
            main_stat_key: main.to_owned(),
            level: 20,
            substats: vec![
                stat("critRate_", 6.2, &[3.1, 3.1]),
                stat("critDMG_", 12.4, &[6.2, 6.2]),
            ],
            unactivated_substats: Vec::new(),
            location: None,
            lock: Some(false),
            extra: BTreeMap::new(),
        };
        let candidate = CapturedArtifact {
            set_key: "EmblemOfSeveredFate".to_owned(),
            slot_key: "goblet".to_owned(),
            rarity: 5,
            main_stat_key: "pyro_dmg_".to_owned(),
            level: 20,
            substats: vec![
                stat("critRate_", 9.3, &[3.1, 3.1, 3.1]),
                stat("critDMG_", 12.4, &[6.2, 6.2]),
                stat("atk_", 9.4, &[4.7, 4.7]),
                stat("hp_", 9.4, &[4.7, 4.7]),
            ],
            unactivated_substats: Vec::new(),
            location: None,
            lock: Some(true),
            extra: BTreeMap::new(),
        };
        let inventory = Inventory {
            weapons: Vec::new(),
            artifacts: vec![
                simple("flower", "hp"),
                simple("plume", "atk"),
                simple("sands", "atk_"),
                candidate,
                simple("circlet", "critRate_"),
            ],
            materials: BTreeMap::from([
                ("Mora".to_owned(), 1000),
                ("SanctifyingElixir".to_owned(), 15),
                ("DustOfEnlightenment".to_owned(), 7),
            ]),
        };
        crate::inventory::save_captured_inventory(db, uid, &inventory, 1_760_000_000_000)
            .map(|_| ())
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one resource fixture covers material prefill, refresh, persistence, toggles and UID isolation"
    )]
    fn resource_budget_prefill_refresh_and_progress_persistence()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = crate::local_db::TempDb::with_uids("planner-resource", &[UID, UID_OTHER])?;
        let db = &*temp;
        let data = data_pack();
        seed_roster(db, UID)?;
        seed_resource_inventory(db, UID)?;
        let hu_tao = target("hutao", "HuTao", 10);
        store::save_build_target(db, UID, &hu_tao)?;

        let mut state = PlannerUiState::default();
        let initial = snapshot_json(Ok(db), Some(UID), Some(&data), &state);
        assert_eq!(initial["resource"]["elixirBudget"], 15);
        assert_eq!(initial["resource"]["elixirBudgetSource"], "inventory");
        assert_eq!(initial["resource"]["dustBudget"], 7);
        assert_eq!(initial["resource"]["dustBudgetSource"], "inventory");
        assert!(initial["resource"]["report"].is_null());
        assert_eq!(
            initial["resource"]["slotCosts"]["elixir"]
                .as_array()
                .map(Vec::len),
            Some(5)
        );

        refresh_resource(
            db,
            &mut state,
            UID,
            &json!({ "targetId": "hutao", "onlyInitialFour": false }),
        )?;
        let refreshed = snapshot_json(Ok(db), Some(UID), Some(&data), &state);
        assert_eq!(refreshed["resource"]["targetId"], "hutao");
        let report = &refreshed["resource"]["report"];
        assert!(report["baselineScore"].as_f64().is_some());
        assert_eq!(report["elixir"]["rows"].as_array().map(Vec::len), Some(5));
        assert_eq!(report["elixir"]["rows"][0]["slot"], "flower");
        assert_eq!(report["elixir"]["rows"][0]["cost"], 1);
        assert_eq!(report["elixir"]["rows"][2]["cost"], 2);
        assert_eq!(report["elixir"]["rows"][3]["cost"], 4);
        assert_eq!(report["elixir"]["rows"][4]["cost"], 3);
        let elixir_rows = report["elixir"]["rows"].as_array().expect("elixir rows");
        assert!(
            elixir_rows
                .iter()
                .any(|row| row["hasRecommendation"] == true)
        );
        for row in elixir_rows {
            if row["hasRecommendation"] == true {
                assert_eq!(row["setKey"], "GladiatorsFinale");
            } else {
                assert!(row["setKey"].is_null());
            }
        }
        assert!(report["dust"]["total"].as_u64().is_some());
        assert!(
            report["dust"]["rows"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
        );
        let dust_rows = report["dust"]["rows"].as_array().expect("dust rows");
        for row in dust_rows {
            assert_eq!(row["setKey"], "EmblemOfSeveredFate");
        }

        refresh_resource(
            db,
            &mut state,
            UID,
            &json!({ "targetId": "hutao", "onlyInitialFour": true }),
        )?;
        let filtered = snapshot_json(Ok(db), Some(UID), Some(&data), &state);
        assert_eq!(filtered["resource"]["onlyInitialFour"], true);
        for row in filtered["resource"]["report"]["dust"]["rows"]
            .as_array()
            .expect("dust rows")
        {
            assert_eq!(row["initialFour"], true);
        }

        let saved = save_resource(
            db,
            &mut state,
            UID,
            &json!({
                "targetId": "hutao",
                "elixirBudget": 3,
                "dustBudget": null,
                "progress": 4,
                "stage": 2,
                "days": 10,
                "dailyResin": 120,
                "onlyInitialFour": true,
            }),
        )?;
        assert_eq!(saved.message(), "已保存霜尘规划设置");
        let persisted = store::load_resource_state(db, UID)?;
        assert_eq!(persisted.elixir_budget, Some(3));
        assert_eq!(persisted.dust_budget, None);
        assert_eq!(persisted.enlightenment_progress, 4);
        assert_eq!(persisted.enlightenment_stage, 2);
        assert_eq!(persisted.planning_days, 10);
        assert_eq!(persisted.daily_resin, 120);
        let after_save = snapshot_json(Ok(db), Some(UID), Some(&data), &state);
        assert_eq!(after_save["resource"]["elixirBudget"], 3);
        assert_eq!(after_save["resource"]["elixirBudgetSource"], "manual");
        assert_eq!(after_save["resource"]["dustBudget"], 7);
        assert_eq!(after_save["resource"]["dustBudgetSource"], "inventory");
        assert_eq!(after_save["resource"]["nextGuarantee"], 4);
        assert_eq!(after_save["resource"]["days"], 10);
        assert_eq!(after_save["resource"]["dailyResin"], 120);
        let dust_row = &after_save["resource"]["report"]["dust"]["rows"][0];
        assert!(
            dust_row["enlightenmentPreview"]
                .as_str()
                .is_some_and(|label| label.contains("触发 4 次保底"))
        );

        save_resource(
            db,
            &mut state,
            UID,
            &json!({ "targetId": "hutao", "elixirBudget": null, "dustBudget": 2 }),
        )?;
        let reset = store::load_resource_state(db, UID)?;
        assert_eq!(reset.elixir_budget, None);
        assert_eq!(reset.dust_budget, Some(2));
        let after_reset = snapshot_json(Ok(db), Some(UID), Some(&data), &state);
        assert_eq!(after_reset["resource"]["elixirBudgetSource"], "inventory");
        assert_eq!(after_reset["resource"]["dustBudgetSource"], "manual");

        let other = snapshot_json(
            Ok(db),
            Some(UID_OTHER),
            Some(&data),
            &PlannerUiState::default(),
        );
        assert_eq!(other["resource"]["elixirBudget"], 0);
        assert_eq!(other["resource"]["elixirBudgetSource"], "missing");
        assert_eq!(other["resource"]["dustBudget"], 0);
        assert_eq!(
            store::load_resource_state(db, UID_OTHER)?.elixir_budget,
            None
        );
        Ok(())
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one resource fixture covers background progress, completion projection and cancellation"
    )]
    fn resource_long_run_projects_progress_completion_and_cancellation()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = crate::local_db::TempDb::with_uids("planner-resource-long", &[UID])?;
        let db = &*temp;
        let data = data_pack();
        seed_roster(db, UID)?;
        seed_resource_inventory(db, UID)?;
        let hu_tao = target("hutao", "HuTao", 10);
        store::save_build_target(db, UID, &hu_tao)?;

        let mut state = PlannerUiState::default();
        let request = json!({
            "targetId": "hutao",
            "onlyInitialFour": false,
            "progress": 5,
            "stage": 1,
            "days": 2,
            "dailyResin": 40,
            "seed": 42,
            "trials": 8,
        });
        let long_request = prepare_resource_long(db, &mut state, UID, &request)?;
        assert_eq!(long_request.farm.days, 2);
        assert_eq!(long_request.farm.daily_resin, 40);
        assert_eq!(long_request.farm.seed, 42);
        assert_eq!(long_request.farm.trials, 8);
        assert_eq!(long_request.farm.enlightenment_progress, 5);
        assert_eq!(long_request.farm.enlightenment_stage, 1);
        let persisted = store::load_resource_state(db, UID)?;
        assert_eq!(persisted.planning_days, 2);
        assert_eq!(persisted.daily_resin, 40);
        assert_eq!(persisted.enlightenment_progress, 5);
        assert_eq!(persisted.enlightenment_stage, 1);

        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU64::new(0));
        begin_resource_long(
            &mut state,
            UID,
            Some("hutao"),
            Arc::clone(&cancel),
            Arc::clone(&progress),
        );
        let running = snapshot_json(Ok(db), Some(UID), Some(&data), &state);
        assert_eq!(running["resource"]["longRun"]["running"], true);
        let progress_json = resource_progress_json(&state);
        assert_eq!(progress_json["active"], true);
        progress.store(0.5_f64.to_bits(), Ordering::Relaxed);
        let mid = resource_progress_json(&state);
        assert!((mid["progress"].as_f64().unwrap_or(0.0) - 0.5).abs() < 1e-9);

        let engine = ResourceEngine::baseline()?;
        let plan = engine.farm_plan(
            &long_request.inventory,
            &long_request.target,
            &long_request.farm,
            &artifact_engine::FarmControl::new(),
        )?;
        assert!(!plan.cancelled);
        store_resource_long(&mut state, UID, plan);
        let completed = snapshot_json(Ok(db), Some(UID), Some(&data), &state);
        assert_eq!(completed["resource"]["longRun"]["running"], false);
        assert!(
            (completed["resource"]["longRun"]["progress"]
                .as_f64()
                .unwrap_or(0.0)
                - 1.0)
                .abs()
                < 1e-9
        );
        assert_eq!(
            completed["resource"]["longRun"]["result"]["cancelled"],
            false
        );
        assert_eq!(
            completed["resource"]["longRun"]["result"]["slotDiagnostics"]
                .as_array()
                .map(Vec::len),
            Some(5)
        );
        let comparisons = completed["resource"]["longRun"]["result"]["comparisons"]
            .as_array()
            .expect("comparisons");
        assert!(
            comparisons
                .iter()
                .any(|row| row["resource"] == "elixir" && row["setKey"] == "GladiatorsFinale")
        );
        assert!(
            comparisons
                .iter()
                .any(|row| row["resource"] == "dust" && row["setKey"] == "EmblemOfSeveredFate")
        );
        assert!(
            comparisons
                .iter()
                .all(|row| row["setKey"].as_str().is_some_and(|key| !key.is_empty()))
        );
        assert_eq!(resource_progress_json(&state)["active"], false);

        // Cancellation path records a cancelled result without comparisons.
        let cancel_token = Arc::new(AtomicBool::new(true));
        let progress_token = Arc::new(AtomicU64::new(0));
        begin_resource_long(
            &mut state,
            UID,
            Some("hutao"),
            Arc::clone(&cancel_token),
            progress_token,
        );
        let cancelled_plan = engine.farm_plan(
            &long_request.inventory,
            &long_request.target,
            &long_request.farm,
            &artifact_engine::FarmControl::new().with_cancel(cancel_token.as_ref()),
        )?;
        assert!(cancelled_plan.cancelled);
        store_resource_long(&mut state, UID, cancelled_plan);
        let cancelled = snapshot_json(Ok(db), Some(UID), Some(&data), &state);
        assert_eq!(
            cancelled["resource"]["longRun"]["result"]["cancelled"],
            true
        );
        assert_eq!(
            cancelled["resource"]["longRun"]["result"]["comparisons"]
                .as_array()
                .map(Vec::len),
            Some(0)
        );
        Ok(())
    }
}
