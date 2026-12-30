//! Typed growth bridge contracts (C4 / #340).
//!
//! Growth plan responses and editor/preview requests use `#[derive(JsObject)]`
//! types; the internal JSON projection is converted at the module boundary so
//! revision-keyed cache semantics stay unchanged.

use crate::error_text::NoticeSnapshot;
use crate::profile::contracts::ProfileIconRef;
use nsh_core::element::{JsHost, JsIn, JsOwned, PropError, TsTypes, from_json};
use nsh_core::prelude::*;
use serde_json::Value;

/// Growth plan subject kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum GrowthKind {
    /// Character growth plan.
    #[default]
    Character,
    /// Weapon growth plan.
    Weapon,
}

impl GrowthKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Character => "character",
            Self::Weapon => "weapon",
        }
    }
}

impl JsValue for GrowthKind {
    fn ts_type(_types: &mut TsTypes) -> String {
        "\"character\" | \"weapon\"".to_owned()
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        match value.as_string().as_deref() {
            Some("character") => Ok(Self::Character),
            Some("weapon") => Ok(Self::Weapon),
            _ => Err(value.expected("a growth kind")),
        }
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        Ok(JsOwned::new(host, host.new_string(self.as_str())?))
    }
}

/// Request calculating one growth preview.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthPreviewRequest {
    /// Target UID.
    pub uid: String,
    /// Plan subject kind.
    pub kind: GrowthKind,
    /// Catalog item key.
    pub item_key: String,
    /// Current progress field values.
    pub current: Vec<String>,
    /// Target progress field values.
    pub target: Vec<String>,
}

/// Request saving one growth plan.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthSaveRequest {
    /// Target UID.
    pub uid: String,
    /// Plan subject kind.
    pub kind: GrowthKind,
    /// Catalog item key.
    pub item_key: String,
    /// Current progress field values.
    pub current: Vec<String>,
    /// Target progress field values.
    pub target: Vec<String>,
}

/// Per-kind dashboard plan lists.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthDashboardPlans {
    /// Character growth plans.
    pub character: Vec<GrowthDashboardPlan>,
    /// Weapon growth plans.
    pub weapon: Vec<GrowthDashboardPlan>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthPlanSummary {
    pub key: String,
    pub name: String,
    pub current_level: f64,
    pub target_level: f64,
    pub label: String,
    pub test_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthPlansResponse {
    pub ok: bool,
    pub error: Option<String>,
    pub kind: Option<GrowthKind>,
    pub subject: Option<String>,
    pub prefix: Option<String>,
    pub uid: Option<String>,
    pub page_size: Option<f64>,
    pub items: Vec<GrowthPlanSummary>,
    pub total: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthSearchItem {
    pub key: String,
    pub name: String,
    pub label: String,
    pub icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthSearchResponse {
    pub ok: bool,
    pub error: Option<String>,
    pub kind: Option<GrowthKind>,
    pub subject: Option<String>,
    pub prefix: Option<String>,
    pub query: Option<String>,
    pub page: Option<f64>,
    pub page_count: Option<f64>,
    pub total: Option<f64>,
    pub items: Vec<GrowthSearchItem>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthEditorResponse {
    pub ok: bool,
    pub error: Option<String>,
    pub kind: Option<GrowthKind>,
    pub key: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub current: Vec<String>,
    pub target: Vec<String>,
    pub field_keys: Vec<String>,
    pub field_labels: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct MaterialLink {
    pub category: String,
    pub slug: String,
    pub name: String,
    pub link_label: String,
    pub test_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthDashboardCraft {
    pub source_id: f64,
    pub source_key: Option<String>,
    pub source_name: String,
    pub source_have: f64,
    pub source_icon: Option<ProfileIconRef>,
    pub source_rarity: f64,
    pub consume: f64,
    #[prop(rename = "yield")]
    pub yield_count: f64,
    pub mora_cost: f64,
    pub combined_have: f64,
    pub enough: bool,
    pub gap_after_craft: f64,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct MaterialRow {
    pub id: f64,
    pub name: Option<String>,
    pub test_id: String,
    pub line: String,
    pub needed: Option<f64>,
    pub available: Option<f64>,
    pub shortfall: Option<f64>,
    pub crafted: Option<bool>,
    pub gap_after_craft: Option<f64>,
    pub craft: Option<GrowthDashboardCraft>,
    pub icon: Option<ProfileIconRef>,
    pub rarity: Option<f64>,
    pub link: Option<MaterialLink>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthDashboardPlan {
    pub kind: GrowthKind,
    pub key: String,
    pub name: String,
    pub icon: Option<ProfileIconRef>,
    pub current: Vec<String>,
    pub target: Vec<String>,
    pub current_line: String,
    pub ready: bool,
    pub materials: Vec<MaterialRow>,
    pub experience: Option<GrowthExperience>,
    pub remaining_gap: Option<f64>,
    pub experience_shortfall: Option<f64>,
    pub stock: Option<GrowthStock>,
    pub preview_error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthSummaryRow {
    pub id: f64,
    pub name: String,
    pub needed: f64,
    pub available: f64,
    pub shortfall: f64,
    pub gap_after_craft: f64,
    pub crafted: bool,
    pub craft: Option<GrowthDashboardCraft>,
    pub icon: Option<ProfileIconRef>,
    pub rarity: f64,
    pub is_mora: bool,
    pub is_experience: bool,
    pub days: Vec<String>,
    pub domain_name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthUpgradeableItem {
    pub kind: GrowthKind,
    pub key: String,
    pub name: String,
    pub icon: Option<ProfileIconRef>,
    pub line: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthTodayRow {
    pub id: f64,
    pub name: String,
    pub shortfall: f64,
    pub icon: Option<ProfileIconRef>,
    pub rarity: f64,
    pub domain_name: String,
    pub days: Option<Vec<String>>,
    pub is_today: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthWeekday {
    pub index: f64,
    pub label: String,
    pub full: String,
    pub today: bool,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthDashboardResponse {
    pub ok: bool,
    pub error: Option<String>,
    pub uid: Option<String>,
    pub stock: Option<GrowthStock>,
    pub plans: GrowthDashboardPlans,
    pub upgradeable: Vec<GrowthUpgradeableItem>,
    pub summary: GrowthDashboardResponseSummary,
    pub today: GrowthDashboardResponseToday,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthDashboardResponseSummary {
    pub rows: Vec<GrowthSummaryRow>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthDashboardResponseToday {
    pub weekday: f64,
    pub weekday_label: Option<String>,
    pub weekdays: Vec<GrowthWeekday>,
    pub open: Vec<GrowthTodayRow>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthStock {
    pub state: String,
    pub source_label: String,
    pub source_value: String,
    pub captured_label: Option<String>,
    pub captured_value: Option<String>,
    pub stale: Option<bool>,
    pub stale_label: Option<String>,
    pub empty_title: Option<String>,
    pub empty_hint: Option<String>,
    pub action_label: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthExperienceRow {
    pub id: f64,
    pub name: Option<String>,
    pub test_id: String,
    pub line: String,
    pub available: Option<f64>,
    pub icon: Option<ProfileIconRef>,
    pub rarity: Option<f64>,
    pub link: Option<MaterialLink>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthExperience {
    pub properties: Vec<GrowthExperienceProperties>,
    pub instruction: String,
    pub rows: Vec<GrowthExperienceRow>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthExperienceProperties {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthPreviewResponse {
    pub ok: bool,
    pub error: Option<String>,
    pub stock: Option<GrowthStock>,
    pub materials: Option<Vec<MaterialRow>>,
    pub no_materials: Option<bool>,
    pub remaining_gap: Option<f64>,
    pub experience_shortfall: Option<f64>,
    pub upgradeable: Option<bool>,
    pub experience: Option<GrowthExperience>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GrowthSaveResponse {
    pub ok: bool,
    pub error: Option<String>,
    pub notice: NoticeSnapshot,
}

/// Converts one growth dashboard JSON projection into the typed response.
pub(crate) fn dashboard_from_value(value: &Value) -> GrowthDashboardResponse {
    from_projection(value, "growth dashboard")
}

/// Converts one saved-plan list JSON projection into the typed response.
pub(crate) fn plans_from_value(value: &Value) -> GrowthPlansResponse {
    from_projection(value, "growth plans")
}

/// Converts one catalog search JSON projection into the typed response.
pub(crate) fn search_from_value(value: &Value) -> GrowthSearchResponse {
    from_projection(value, "growth search")
}

/// Converts one editor metadata JSON projection into the typed response.
pub(crate) fn editor_from_value(value: &Value) -> GrowthEditorResponse {
    from_projection(value, "growth editor")
}

/// Converts one preview JSON projection into the typed response.
pub(crate) fn preview_from_value(value: &Value) -> GrowthPreviewResponse {
    from_projection(value, "growth preview")
}

/// Converts one save/delete JSON projection into the typed response.
pub(crate) fn save_from_value(value: &Value) -> GrowthSaveResponse {
    from_projection(value, "growth save")
}

/// Converts one typed growth request into the JSON shape consumed by projections.
pub(crate) fn request_json<T: JsValue>(request: &T) -> Value {
    nsh_core::element::to_json(request).unwrap_or(Value::Null)
}

/// Builds an unavailable-response payload with the full dashboard shape.
pub(crate) fn empty_dashboard_response(ok: bool, error: Option<String>) -> GrowthDashboardResponse {
    GrowthDashboardResponse {
        ok,
        error,
        uid: None,
        stock: None,
        plans: GrowthDashboardPlans::default(),
        upgradeable: Vec::new(),
        summary: GrowthDashboardResponseSummary { rows: Vec::new() },
        today: GrowthDashboardResponseToday {
            weekday: 0.0,
            weekday_label: None,
            weekdays: Vec::new(),
            open: Vec::new(),
        },
    }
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
