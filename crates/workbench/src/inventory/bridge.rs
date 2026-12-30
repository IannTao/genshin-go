//! Strongly typed projection bridge for the TSX inventory snapshot page.
//!
//! Notice, tone and page-window projections follow
//! `docs/architecture/reactive-bridge.md`.
//!
//! Snapshot history, category filtering, search, sorting, import previews and
//! writes stay in Rust. Only the current page of resolved item cards and the
//! lightweight status/history projection cross into `QuickJS`.

use super::{
    ALL, ARTIFACTS, MATERIALS, SnapshotDiff, WEAPONS,
    analysis::{self, CachedAnalysis, CachedEnhancement, EnhanceCache, TriageCache},
    archive::{Archive, Artifact, CaptureTime, Inventory, Weapon},
    slot_label, stat_label,
    store::{self, Header, ImportEffect},
};
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data, EntryRef},
    error_text::{Notice, NoticeSnapshot, danger, local_db},
    item_icon,
    launcher::MiyoushePort,
    page_window::PageWindow,
    profile::{Profile, snapshot_time_from_raw},
};
use artifact_engine::{
    BuildTarget, EnhanceQuery, EnhanceSort, TriageCategory, TriageLabels, TriageRuleKind,
    TriageSettings,
    builds::filters::FilterPlan,
    triage::{purpose_label, slot_label as engine_slot_label, stat_label as engine_stat_label},
};
use genshin_go_core::local_db::{GrantScope, LocalDb};
use nsh_core::element::pick_save_path;
use nsh_core::file_dialog::{FileFilter, SaveDialog};
use nsh_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
};

const PAGE_SIZE: usize = 30;
const MAX_PAGE_SIZE: usize = 60;
const HISTORY_PAGE_SIZE: usize = 20;
const DISPLAY_TIMEZONE: &str = "UTC+8";

/// Icon request projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryIconRequest {
    /// Encyclopedia category key.
    pub category: String,
    /// Entry icon key.
    pub key: String,
    /// Artifact slot key.
    pub slot: Option<String>,
}

/// Link to the matching encyclopedia entry.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryLinkRef {
    /// Encyclopedia category key.
    pub category: String,
    /// Stable encyclopedia slug.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// Trail label.
    pub trail_name: String,
    /// Link test id.
    pub test_id: String,
}

/// One artifact substat line.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryArtifactSubstatDetail {
    /// Stat key.
    pub key: String,
    /// Stat label.
    pub label: String,
    /// Formatted value.
    pub value: String,
    /// Growth roll count.
    pub growth_count: Option<u32>,
    /// Full display line.
    pub text: String,
}

/// Artifact detail projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryArtifactDetail {
    /// Initial substat count label.
    pub initial_label: Option<String>,
    /// Activated substats.
    pub substats: Vec<InventoryArtifactSubstatDetail>,
    /// Unactivated substats.
    pub unactivated: Vec<InventoryArtifactSubstatDetail>,
}

/// One inventory row projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryRow {
    /// Position on the page.
    pub position: usize,
    /// Source record index.
    pub index: usize,
    /// Row kind: `weapon`, `artifact` or `material`.
    pub kind: String,
    /// Entry key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Subtitle.
    pub subtitle: String,
    /// Detail line.
    pub detail: String,
    /// Type label.
    pub type_label: String,
    /// Tag label.
    pub tag: String,
    /// Rarity.
    pub rarity: u32,
    /// Level.
    pub level: u32,
    /// Quantity.
    pub quantity: u32,
    /// Icon request.
    pub icon: Option<InventoryIconRequest>,
    /// Encyclopedia link.
    pub link: Option<InventoryLinkRef>,
    /// Missing-entry fallback text.
    pub missing_text: Option<String>,
    /// Artifact detail.
    pub artifact: Option<InventoryArtifactDetail>,
    /// Artifact slot key.
    pub slot_key: Option<String>,
    /// Artifact slot label.
    pub slot_label: Option<String>,
    /// Artifact set key.
    pub set_key: Option<String>,
    /// Main stat text.
    pub main_stat_text: Option<String>,
    /// Whether locked.
    pub locked: bool,
    /// Whether equipped.
    pub equipped: bool,
    /// Owner character key.
    pub owner_key: Option<String>,
    /// Owner character name.
    pub owner_name: Option<String>,
    /// Owner icon request.
    pub owner_icon: Option<InventoryIconRequest>,
    /// Title test id.
    pub title_test_id: String,
    /// Subtitle test id.
    pub subtitle_test_id: String,
    /// Detail test id.
    pub detail_test_id: String,
    /// Card test id.
    pub card_test_id: String,
    /// Icon test id.
    pub icon_test_id: String,
}

/// One material diff row.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryDiffMaterial {
    /// Position on the page.
    pub position: usize,
    /// Source record index.
    pub index: usize,
    /// Row kind.
    pub kind: String,
    /// Entry key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Subtitle.
    pub subtitle: String,
    /// Detail line.
    pub detail: String,
    /// Type label.
    pub type_label: String,
    /// Tag label.
    pub tag: String,
    /// Rarity.
    pub rarity: u32,
    /// Level.
    pub level: u32,
    /// Quantity.
    pub quantity: u32,
    /// Icon request.
    pub icon: Option<InventoryIconRequest>,
    /// Encyclopedia link.
    pub link: Option<InventoryLinkRef>,
    /// Missing-entry fallback text.
    pub missing_text: Option<String>,
    /// Artifact detail.
    pub artifact: Option<InventoryArtifactDetail>,
    /// Artifact slot key.
    pub slot_key: Option<String>,
    /// Artifact slot label.
    pub slot_label: Option<String>,
    /// Artifact set key.
    pub set_key: Option<String>,
    /// Main stat text.
    pub main_stat_text: Option<String>,
    /// Whether locked.
    pub locked: bool,
    /// Whether equipped.
    pub equipped: bool,
    /// Owner character key.
    pub owner_key: Option<String>,
    /// Owner character name.
    pub owner_name: Option<String>,
    /// Owner icon request.
    pub owner_icon: Option<InventoryIconRequest>,
    /// Title test id.
    pub title_test_id: String,
    /// Subtitle test id.
    pub subtitle_test_id: String,
    /// Detail test id.
    pub detail_test_id: String,
    /// Card test id.
    pub card_test_id: String,
    /// Icon test id.
    pub icon_test_id: String,
    /// Base quantity.
    pub base: u32,
    /// Target quantity.
    pub target: u32,
    /// Delta.
    pub delta: i64,
    /// Diff row test id.
    pub test_id: String,
}

/// One new weapon diff row.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryDiffWeapon {
    /// Position on the page.
    pub position: usize,
    /// Source record index.
    pub index: usize,
    /// Row kind.
    pub kind: String,
    /// Entry key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Subtitle.
    pub subtitle: String,
    /// Detail line.
    pub detail: String,
    /// Type label.
    pub type_label: String,
    /// Tag label.
    pub tag: String,
    /// Rarity.
    pub rarity: u32,
    /// Level.
    pub level: u32,
    /// Quantity.
    pub quantity: u32,
    /// Icon request.
    pub icon: Option<InventoryIconRequest>,
    /// Encyclopedia link.
    pub link: Option<InventoryLinkRef>,
    /// Missing-entry fallback text.
    pub missing_text: Option<String>,
    /// Artifact detail.
    pub artifact: Option<InventoryArtifactDetail>,
    /// Artifact slot key.
    pub slot_key: Option<String>,
    /// Artifact slot label.
    pub slot_label: Option<String>,
    /// Artifact set key.
    pub set_key: Option<String>,
    /// Main stat text.
    pub main_stat_text: Option<String>,
    /// Whether locked.
    pub locked: bool,
    /// Whether equipped.
    pub equipped: bool,
    /// Owner character key.
    pub owner_key: Option<String>,
    /// Owner character name.
    pub owner_name: Option<String>,
    /// Owner icon request.
    pub owner_icon: Option<InventoryIconRequest>,
    /// Title test id.
    pub title_test_id: String,
    /// Subtitle test id.
    pub subtitle_test_id: String,
    /// Detail test id.
    pub detail_test_id: String,
    /// Card test id.
    pub card_test_id: String,
    /// Icon test id.
    pub icon_test_id: String,
    /// Diff row test id.
    pub test_id: String,
}

/// One artifact transition diff row.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryDiffArtifact {
    /// Position on the page.
    pub position: usize,
    /// Source record index.
    pub index: usize,
    /// Row kind.
    pub kind: String,
    /// Entry key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Subtitle.
    pub subtitle: String,
    /// Detail line.
    pub detail: String,
    /// Type label.
    pub type_label: String,
    /// Tag label.
    pub tag: String,
    /// Rarity.
    pub rarity: u32,
    /// Level.
    pub level: u32,
    /// Quantity.
    pub quantity: u32,
    /// Icon request.
    pub icon: Option<InventoryIconRequest>,
    /// Encyclopedia link.
    pub link: Option<InventoryLinkRef>,
    /// Missing-entry fallback text.
    pub missing_text: Option<String>,
    /// Artifact detail.
    pub artifact: Option<InventoryArtifactDetail>,
    /// Artifact slot key.
    pub slot_key: Option<String>,
    /// Artifact slot label.
    pub slot_label: Option<String>,
    /// Artifact set key.
    pub set_key: Option<String>,
    /// Main stat text.
    pub main_stat_text: Option<String>,
    /// Whether locked.
    pub locked: bool,
    /// Whether equipped.
    pub equipped: bool,
    /// Owner character key.
    pub owner_key: Option<String>,
    /// Owner character name.
    pub owner_name: Option<String>,
    /// Owner icon request.
    pub owner_icon: Option<InventoryIconRequest>,
    /// Title test id.
    pub title_test_id: String,
    /// Subtitle test id.
    pub subtitle_test_id: String,
    /// Detail test id.
    pub detail_test_id: String,
    /// Card test id.
    pub card_test_id: String,
    /// Icon test id.
    pub icon_test_id: String,
    /// Transition kind: `upgrade` or `new`.
    pub transition_kind: String,
    /// Old level.
    pub old_level: Option<u32>,
    /// New level.
    pub new_level: u32,
    /// Old substat count.
    pub old_substats: Option<u32>,
    /// New substat count.
    pub new_substats: u32,
    /// Diff row test id.
    pub test_id: String,
}

/// One artifact set option.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventorySetOption {
    /// Set key.
    pub key: String,
    /// Set label.
    pub label: String,
    /// Count.
    pub count: usize,
    /// Rarity.
    pub rarity: u32,
    /// Icon request.
    pub icon: Option<InventoryIconRequest>,
    /// Test id.
    pub test_id: String,
    /// Position.
    pub position: usize,
}

/// Latest export summary.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryExportSummary {
    /// UID.
    pub uid: String,
    /// Weapon count.
    pub weapons: usize,
    /// Artifact count.
    pub artifacts: usize,
    /// Material count.
    pub materials: usize,
    /// Coverage bitmask.
    pub coverage: u32,
    /// Coverage label.
    pub coverage_label: String,
    /// Captured display.
    pub captured_display: String,
}

/// Snapshot summary in diff responses.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventorySnapshotSummary {
    /// Snapshot id.
    pub id: i64,
    /// Captured display.
    pub captured_display: String,
    /// Source label.
    pub source_label: String,
    /// Coverage bitmask.
    pub coverage: u32,
    /// Coverage label.
    pub coverage_label: String,
}

/// Comparable category flags.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryDiffComparable {
    /// Materials comparable.
    pub materials: bool,
    /// Weapons comparable.
    pub weapons: bool,
    /// Artifacts comparable.
    pub artifacts: bool,
}

/// Snapshot diff response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryDiffResponse {
    /// Whether available.
    pub available: bool,
    /// Error text.
    pub error: Option<String>,
    /// Active UID.
    pub uid: Option<String>,
    /// Whether enough snapshots exist.
    pub enough: Option<bool>,
    /// Snapshot count.
    pub total: Option<usize>,
    /// History items.
    pub history: Option<Vec<InventoryHistoryItem>>,
    /// Base snapshot id.
    pub base_id: Option<i64>,
    /// Target snapshot id.
    pub target_id: Option<i64>,
    /// Base snapshot summary.
    pub base: Option<InventorySnapshotSummary>,
    /// Target snapshot summary.
    pub target: Option<InventorySnapshotSummary>,
    /// Comparable flags.
    pub comparable: Option<InventoryDiffComparable>,
    /// Mora diff.
    pub mora: Option<InventoryDiffMaterial>,
    /// Material diffs.
    pub materials: Option<Vec<InventoryDiffMaterial>>,
    /// New weapons.
    pub new_weapons: Option<Vec<InventoryDiffWeapon>>,
    /// Upgraded artifacts.
    pub upgraded_artifacts: Option<Vec<InventoryDiffArtifact>>,
    /// New artifacts.
    pub new_artifacts: Option<Vec<InventoryDiffArtifact>>,
    /// Sync projection.
    pub sync: Option<InventorySyncProjection>,
}

/// Order option.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryOrderOption {
    /// Order key.
    pub key: String,
    /// Order label.
    pub label: String,
    /// Test id.
    pub test_id: String,
}

/// Snapshot status projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryStatusProjection {
    /// History index.
    pub index: usize,
    /// Snapshot id.
    pub id: i64,
    /// Active UID.
    pub uid: String,
    /// Captured display.
    pub captured_display: String,
    /// Relative captured time.
    pub captured_relative: Option<String>,
    /// Whether stale.
    pub stale: bool,
    /// Source label.
    pub source_label: String,
    /// Snapshot kind label.
    pub kind: String,
    /// Coverage bitmask.
    pub coverage: u32,
    /// Coverage label.
    pub coverage_label: String,
}

/// History item.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryHistoryItem {
    /// History index.
    pub index: usize,
    /// Snapshot id.
    pub id: i64,
    /// Label.
    pub label: String,
    /// Captured display.
    pub captured_display: String,
    /// Source label.
    pub source_label: String,
    /// Coverage bitmask.
    pub coverage: u32,
    /// Coverage label.
    pub coverage_label: String,
    /// Whether latest.
    pub is_latest: bool,
}

/// History page.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryHistoryPage {
    /// Page index.
    pub page: usize,
    /// Page count.
    pub page_count: usize,
    /// Page size.
    pub page_size: usize,
    /// Total items.
    pub total: usize,
    /// Status text.
    pub status: String,
    /// Items.
    pub items: Vec<InventoryHistoryItem>,
}

/// Sync projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventorySyncProjection {
    /// Whether sync is available.
    pub available: bool,
    /// Unavailable explanation.
    pub unavailable_text: Option<String>,
    /// Account UID.
    pub account_uid: Option<String>,
    /// Description.
    pub description: Option<String>,
    /// Whether running.
    pub running: bool,
    /// Message notice.
    pub message: Option<NoticeSnapshot>,
}

/// Inventory browse response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryBrowseResponse {
    /// Whether available.
    pub available: bool,
    /// Error text.
    pub error: Option<String>,
    /// Active UID.
    pub uid: Option<String>,
    /// Whether history exists.
    pub has_history: Option<bool>,
    /// Total history count.
    pub history_total: Option<usize>,
    /// History page.
    pub history: Option<InventoryHistoryPage>,
    /// Category key.
    pub category: Option<String>,
    /// Category label.
    pub category_label: Option<String>,
    /// Order options.
    pub orders: Option<Vec<InventoryOrderOption>>,
    /// Order key.
    pub order: Option<String>,
    /// Selected history index.
    pub selected_index: Option<usize>,
    /// Status projection.
    pub status: Option<InventoryStatusProjection>,
    /// Missing text.
    pub missing_text: Option<String>,
    /// Whether category records are missing.
    pub category_records_missing: Option<bool>,
    /// Summary.
    pub summary: Option<String>,
    /// Total rows.
    pub total: Option<usize>,
    /// Page index.
    pub page: Option<usize>,
    /// Page count.
    pub page_count: Option<usize>,
    /// Page size.
    pub page_size: Option<usize>,
    /// Rows.
    pub rows: Option<Vec<InventoryRow>>,
    /// Set options.
    pub set_options: Option<Vec<InventorySetOption>>,
    /// Export summary.
    pub export_summary: Option<InventoryExportSummary>,
    /// Empty kind.
    pub empty_kind: Option<String>,
    /// Empty title.
    pub empty_title: Option<String>,
    /// Empty message.
    pub empty_message: Option<String>,
    /// Sync projection.
    pub sync: Option<InventorySyncProjection>,
}

/// Captured time projection for imports.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryImportCaptured {
    /// Display time.
    pub display: String,
    /// Relative time.
    pub relative: Option<String>,
    /// Full text.
    pub text: String,
}

/// Import category counts.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryImportCounts {
    /// Weapon count.
    pub weapons: usize,
    /// Artifact count.
    pub artifacts: usize,
    /// Material count.
    pub materials: usize,
}

/// Import metadata.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryImportMetadata {
    /// Pending token.
    pub token: u64,
    /// Source label.
    pub source_label: String,
    /// Source text.
    pub source_text: String,
    /// Declared UID.
    pub declared_uid: Option<String>,
    /// Known UIDs.
    pub uids: Vec<String>,
    /// Target label.
    pub target_label: String,
    /// Whether target is missing.
    pub missing_target: bool,
    /// Coverage bitmask.
    pub coverage: u32,
    /// Coverage label.
    pub coverage_label: String,
    /// Coverage text.
    pub coverage_text: String,
    /// Whether partial coverage.
    pub partial_coverage: bool,
    /// Partial coverage text.
    pub partial_text: String,
    /// Omitted categories.
    pub omitted_categories: Vec<String>,
    /// Omitted text.
    pub omitted_text: Option<String>,
    /// Captured time.
    pub captured: Option<InventoryImportCaptured>,
    /// Whether captured time exists.
    pub has_captured_at: bool,
    /// Suggested time.
    pub suggested_time: String,
    /// Counts.
    pub counts: InventoryImportCounts,
    /// Display timezone.
    pub timezone: String,
}

/// Read-import response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryImportReadResponse {
    /// Whether reading succeeded.
    pub ok: bool,
    /// Pending token.
    pub token: Option<u64>,
    /// Metadata.
    pub metadata: Option<InventoryImportMetadata>,
    /// Notice message.
    pub message: Option<NoticeSnapshot>,
}

/// Preview-import response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryImportPreviewResponse {
    /// Whether preview succeeded.
    pub ok: bool,
    /// Preview token.
    pub preview_token: Option<u64>,
    /// Target UID.
    pub uid: Option<String>,
    /// Summary.
    pub summary: Option<String>,
    /// Time text.
    pub time_text: Option<String>,
    /// Current summary.
    pub current_summary: Option<String>,
    /// Effect key.
    pub effect: Option<String>,
    /// Effect text.
    pub effect_text: Option<String>,
    /// Whether confirm is allowed.
    pub can_confirm: Option<bool>,
    /// Confirm label.
    pub confirm_label: Option<String>,
    /// Confirm hint.
    pub confirm_hint: Option<String>,
    /// Notice message.
    pub message: Option<NoticeSnapshot>,
}

/// Commit-import response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryImportCommitResponse {
    /// Whether succeeded.
    pub ok: bool,
    /// Notice message.
    pub message: Option<NoticeSnapshot>,
    /// Backup paths.
    pub backups: Option<Vec<String>>,
    /// Whether the action was cancelled before writing.
    pub cancelled: Option<bool>,
}

/// File picker response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryPickResponse {
    /// Selected path.
    pub path: Option<String>,
    /// Picker error.
    pub error: Option<String>,
}

/// Message-only response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryMessageResponse {
    /// Notice message.
    pub message: Option<NoticeSnapshot>,
}

/// Triage settings.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryTriageSettings {
    /// Protect four-star artifacts.
    pub protect_four_star: bool,
    /// Protect high-level artifacts.
    pub protect_high_level: bool,
    /// High-level threshold.
    pub high_level_min: u32,
    /// Protect equipped artifacts.
    pub protect_equipped: bool,
}

/// Triage settings update request.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryTriageSettingsUpdate {
    /// Protect four-star artifacts.
    pub protect_four_star: Option<bool>,
    /// Protect high-level artifacts.
    pub protect_high_level: Option<bool>,
    /// High-level threshold.
    pub high_level_min: Option<u32>,
    /// Protect equipped artifacts.
    pub protect_equipped: Option<bool>,
}

/// Triage settings response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryTriageSettingsResponse {
    /// Whether succeeded.
    pub ok: bool,
    /// Current settings.
    pub settings: Option<InventoryTriageSettings>,
    /// Notice message.
    pub message: Option<NoticeSnapshot>,
}

/// Triage summary option.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryTriageSummaryOption {
    /// Category key.
    pub key: String,
    /// Label.
    pub label: String,
    /// Count.
    pub count: usize,
}

/// One triage rule.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryTriageRule {
    /// Rule kind.
    pub kind: String,
    /// Rule text.
    pub text: String,
}

/// One triage row.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryTriageRow {
    /// Position on the page.
    pub position: usize,
    /// Source index.
    pub index: usize,
    /// Row kind.
    pub kind: String,
    /// Set key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Subtitle.
    pub subtitle: String,
    /// Rarity.
    pub rarity: u32,
    /// Level.
    pub level: u32,
    /// Slot key.
    pub slot_key: Option<String>,
    /// Slot label.
    pub slot_label: Option<String>,
    /// Set key.
    pub set_key: Option<String>,
    /// Main stat text.
    pub main_stat_text: Option<String>,
    /// Whether locked.
    pub locked: bool,
    /// Whether equipped.
    pub equipped: bool,
    /// Owner key.
    pub owner_key: Option<String>,
    /// Owner name.
    pub owner_name: Option<String>,
    /// Owner icon.
    pub owner_icon: Option<InventoryIconRequest>,
    /// Artifact detail.
    pub artifact: Option<InventoryArtifactDetail>,
    /// Category key.
    pub category_key: String,
    /// Category label.
    pub category_label: String,
    /// Category tone.
    pub category_tone: String,
    /// Target label.
    pub target_label: Option<String>,
    /// Score text.
    pub score_text: Option<String>,
    /// Rules.
    pub rules: Vec<InventoryTriageRule>,
    /// Icon request.
    pub icon: Option<InventoryIconRequest>,
    /// Encyclopedia link.
    pub link: Option<InventoryLinkRef>,
    /// Missing text.
    pub missing_text: Option<String>,
    /// Card test id.
    pub card_test_id: String,
    /// Title test id.
    pub title_test_id: String,
    /// Subtitle test id.
    pub subtitle_test_id: String,
    /// Rules test id.
    pub rules_test_id: String,
    /// Icon test id.
    pub icon_test_id: String,
}

/// Triage page.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryTriagePage {
    /// Filter key.
    pub filter: String,
    /// Total rows.
    pub total: usize,
    /// Page index.
    pub page: usize,
    /// Page count.
    pub page_count: usize,
    /// Page size.
    pub page_size: usize,
    /// Rows.
    pub rows: Vec<InventoryTriageRow>,
}

/// Filter target.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryFilterTarget {
    /// Target id.
    pub target_id: String,
    /// Label.
    pub label: String,
    /// Priority.
    pub priority: u32,
    /// Character key.
    pub character_key: Option<String>,
    /// Character name.
    pub character_name: Option<String>,
    /// Purpose key.
    pub purpose: Option<String>,
    /// Purpose label.
    pub purpose_label: Option<String>,
    /// Icon request.
    pub icon: Option<InventoryIconRequest>,
}

/// Filter slot.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryFilterSlot {
    /// Slot key.
    pub slot_key: String,
    /// Slot label.
    pub slot_label: String,
    /// Slot icon.
    pub slot_icon: Option<InventoryIconRequest>,
    /// Main stats.
    pub main_stats: Vec<String>,
    /// Key substats.
    pub key_substats: Vec<String>,
    /// Main text.
    pub main_text: String,
    /// Substat text.
    pub substat_text: String,
    /// Targets text.
    pub targets_text: String,
    /// Targets.
    pub targets: Vec<InventoryFilterTarget>,
    /// Card test id.
    pub card_test_id: String,
}

/// Filter set.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryFilterSet {
    /// Set key.
    pub set_key: Option<String>,
    /// Set label.
    pub set_label: String,
    /// Set rarity.
    pub set_rarity: Option<u32>,
    /// Set icon.
    pub set_icon: Option<InventoryIconRequest>,
    /// Slots.
    pub slots: Vec<InventoryFilterSlot>,
    /// Targets.
    pub targets: Vec<InventoryFilterTarget>,
    /// Targets text.
    pub targets_text: String,
    /// Card test id.
    pub card_test_id: String,
}

/// Filter projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryFilterProjection {
    /// Target count.
    pub target_count: usize,
    /// Clause count.
    pub clause_count: usize,
    /// Sets.
    pub sets: Vec<InventoryFilterSet>,
}

/// Artifact analysis response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryArtifactAnalysisResponse {
    /// Whether available.
    pub available: bool,
    /// Error text.
    pub error: Option<String>,
    /// Active UID.
    pub uid: Option<String>,
    /// Resolved history index.
    pub selected_index: Option<usize>,
    /// Summary options.
    pub summary: Option<Vec<InventoryTriageSummaryOption>>,
    /// Settings.
    pub settings: Option<InventoryTriageSettings>,
    /// Triage page.
    pub triage: Option<InventoryTriagePage>,
    /// Filter projection.
    pub filters: Option<InventoryFilterProjection>,
}

/// Enhance target option.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryEnhanceTarget {
    /// Target id.
    pub target_id: String,
    /// Label.
    pub label: String,
    /// Character key.
    pub character_key: String,
    /// Character name.
    pub character_name: Option<String>,
    /// Icon request.
    pub icon: Option<InventoryIconRequest>,
    /// Purpose key.
    pub purpose: String,
    /// Priority.
    pub priority: u32,
    /// Whether baseline is available.
    pub baseline_available: bool,
    /// Baseline score.
    pub baseline_score: Option<f64>,
    /// Candidate count.
    pub count: usize,
}

/// Enhance recommendation row.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the enhance projection exposes independent roll, starter and lock/equip flags consumed by TSX"
)]
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryEnhanceRow {
    /// Position on the page.
    pub position: usize,
    /// Source index.
    pub index: usize,
    /// Artifact id.
    pub artifact_id: String,
    /// Row kind.
    pub kind: String,
    /// Set key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Subtitle.
    pub subtitle: String,
    /// Rarity.
    pub rarity: u32,
    /// Level.
    pub level: u32,
    /// Slot key.
    pub slot_key: Option<String>,
    /// Slot label.
    pub slot_label: String,
    /// Main stat text.
    pub main_stat_text: String,
    /// Whether locked.
    pub locked: bool,
    /// Whether equipped.
    pub equipped: bool,
    /// Owner key.
    pub owner_key: Option<String>,
    /// Owner name.
    pub owner_name: Option<String>,
    /// Owner icon.
    pub owner_icon: Option<InventoryIconRequest>,
    /// Target character key.
    pub target_character_key: Option<String>,
    /// Target character name.
    pub target_character_name: Option<String>,
    /// Target icon.
    pub target_icon: Option<InventoryIconRequest>,
    /// Next checkpoint.
    pub next_checkpoint: u32,
    /// Max level.
    pub max_level: u32,
    /// Exact rolls flag.
    pub exact_rolls: bool,
    /// Missing rolls flag.
    pub missing_rolls: bool,
    /// Starter flag.
    pub starter: bool,
    /// Improvement probability.
    pub improvement_probability: Option<f64>,
    /// Expected positive gain.
    pub expected_positive_gain: Option<f64>,
    /// Starter probability.
    pub starter_probability: Option<f64>,
    /// Starter threshold.
    pub starter_threshold: Option<f64>,
    /// Max gain.
    pub max_gain: f64,
    /// Primary target label.
    pub target_label: Option<String>,
    /// Other target labels.
    pub other_target_labels: Vec<String>,
    /// All target labels.
    pub target_labels: Vec<String>,
    /// Artifact detail.
    pub artifact: Option<InventoryArtifactDetail>,
    /// Icon request.
    pub icon: Option<InventoryIconRequest>,
    /// Encyclopedia link.
    pub link: Option<InventoryLinkRef>,
    /// Missing text.
    pub missing_text: Option<String>,
    /// Card test id.
    pub card_test_id: String,
    /// Title test id.
    pub title_test_id: String,
    /// Subtitle test id.
    pub subtitle_test_id: String,
    /// Probability test id.
    pub probability_test_id: String,
    /// Gain test id.
    pub gain_test_id: String,
    /// Checkpoint test id.
    pub checkpoint_test_id: String,
    /// Targets test id.
    pub targets_test_id: String,
    /// Remove test id.
    pub remove_test_id: String,
    /// Icon test id.
    pub icon_test_id: String,
}

/// Enhance response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryEnhanceResponse {
    /// Whether available.
    pub available: bool,
    /// Error text.
    pub error: Option<String>,
    /// Active UID.
    pub uid: Option<String>,
    /// Resolved history index.
    pub selected_index: Option<usize>,
    /// Selected target id.
    pub target_id: Option<String>,
    /// Sort key.
    pub sort: Option<String>,
    /// Target options.
    pub targets: Option<Vec<InventoryEnhanceTarget>>,
    /// Total rows.
    pub total: Option<usize>,
    /// Page index.
    pub page: Option<usize>,
    /// Page count.
    pub page_count: Option<usize>,
    /// Page size.
    pub page_size: Option<usize>,
    /// Excluded count.
    pub excluded_count: Option<usize>,
    /// Rows.
    pub rows: Option<Vec<InventoryEnhanceRow>>,
}

/// Export response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryExportResponse {
    /// Whether succeeded.
    pub ok: bool,
    /// Status key.
    pub status: Option<String>,
    /// Exported path.
    pub path: Option<String>,
    /// Notice message.
    pub message: Option<NoticeSnapshot>,
    /// Weapon count.
    pub weapons: Option<usize>,
    /// Artifact count.
    pub artifacts: Option<usize>,
    /// Material count.
    pub materials: Option<usize>,
}

/// Browse request.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryBrowseRequest {
    /// Category key.
    #[prop(default)]
    pub category: String,
    /// Order key.
    #[prop(default)]
    pub order: String,
    /// Query text.
    #[prop(default)]
    pub query: String,
    /// Page index.
    #[prop(default)]
    pub page: usize,
    /// Optional page size.
    pub page_size: Option<usize>,
    /// Selected history index.
    #[prop(default)]
    pub selected_index: usize,
    /// History page index.
    #[prop(default)]
    pub history_page: usize,
    /// Rarity filter.
    pub rarity: Option<u32>,
    /// Slot filter.
    pub slot: Option<String>,
    /// Set filter.
    pub set: Option<String>,
    /// Locked filter.
    pub locked: Option<String>,
    /// Equipped filter.
    pub equipped: Option<String>,
    /// Weapon type filter.
    pub weapon_type: Option<String>,
}

/// Triage request.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryTriageRequest {
    /// Selected history index.
    #[prop(default)]
    pub selected_index: usize,
    /// View key.
    #[prop(default)]
    pub view: String,
    /// Filter key.
    #[prop(default)]
    pub filter: String,
    /// Page index.
    #[prop(default)]
    pub page: usize,
}

/// Enhance request.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryEnhanceRequest {
    /// Selected history index.
    #[prop(default)]
    pub selected_index: usize,
    /// Target id.
    #[prop(default)]
    pub target_id: String,
    /// Sort key.
    #[prop(default)]
    pub sort: String,
    /// Excluded artifact ids.
    #[prop(default)]
    pub excluded_ids: Vec<String>,
    /// Page index.
    #[prop(default)]
    pub page: usize,
}

/// Diff request.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryDiffRequest {
    /// Base snapshot id.
    pub base_id: Option<i64>,
    /// Target snapshot id.
    pub target_id: Option<i64>,
}

/// Read-import request.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryReadImportRequest {
    /// File path.
    #[prop(default)]
    pub path: String,
}

/// Preview-import request.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryPreviewImportRequest {
    /// Pending token.
    pub token: Option<u64>,
    /// Target UID.
    #[prop(default)]
    pub uid: String,
    /// Timestamp text.
    #[prop(default)]
    pub timestamp: String,
    /// Omitted categories confirmed.
    #[prop(default)]
    pub omitted_confirmed: bool,
}

/// Commit-import request.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InventoryCommitImportRequest {
    /// Pending token.
    #[prop(default)]
    pub token: u64,
    /// Preview token.
    #[prop(default)]
    pub preview_token: u64,
}

/// Runtime services shared by the TSX inventory page and the Rust bridge.
#[derive(Clone)]
pub(crate) struct BridgeServices {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) revision: Signal<u64>,
    pub(crate) encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    pub(crate) miyoushe: Rc<dyn MiyoushePort>,
    #[cfg(feature = "fixture")]
    pub(crate) observers: crate::bridge_observers::BridgeObservers,
}

struct PendingImport {
    token: u64,
    archive: Rc<Archive>,
}

struct PendingPreview {
    token: u64,
    pending_token: u64,
    archive: Rc<Archive>,
    captured_at: CaptureTime,
    plan: store::Preview,
}

#[derive(Default)]
struct SyncState {
    generation: u64,
    running: bool,
    message: Option<(String, Notice)>,
}

#[derive(Clone)]
struct InventoryState {
    db: Result<LocalDb, String>,
    revision: Option<Signal<u64>>,
    changes: Rc<Cell<u64>>,
    encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    miyoushe: Rc<dyn MiyoushePort>,
    next_token: Rc<Cell<u64>>,
    pending: Rc<RefCell<Option<PendingImport>>>,
    preview: Rc<RefCell<Option<PendingPreview>>>,
    sync: Rc<RefCell<SyncState>>,
    triage_cache: Rc<RefCell<TriageCache>>,
    enhance_cache: Rc<RefCell<EnhanceCache>>,
    #[cfg(feature = "fixture")]
    observers: crate::bridge_observers::BridgeObservers,
}

thread_local! {
    static BRIDGE: RefCell<Option<InventoryState>> = const { RefCell::new(None) };
}

/// Installs the shared inventory services for the TSX page.
pub(crate) fn install(services: BridgeServices) {
    let bridge = InventoryState {
        db: services.db,
        revision: Some(services.revision),
        changes: Rc::new(Cell::new(0)),
        encyclopedia: services.encyclopedia,
        miyoushe: services.miyoushe,
        next_token: Rc::new(Cell::new(1)),
        pending: Rc::new(RefCell::new(None)),
        preview: Rc::new(RefCell::new(None)),
        sync: Rc::new(RefCell::new(SyncState::default())),
        triage_cache: Rc::new(RefCell::new(TriageCache::default())),
        enhance_cache: Rc::new(RefCell::new(EnhanceCache::default())),
        #[cfg(feature = "fixture")]
        observers: services.observers,
    };
    BRIDGE.with(|slot| {
        *slot.borrow_mut() = Some(bridge);
    });
}

fn bridge() -> InventoryState {
    BRIDGE
        .with(|slot| slot.borrow().clone())
        .unwrap_or_else(|| InventoryState {
            db: Err("背包数据服务尚未就绪".to_owned()),
            revision: None,
            changes: Rc::new(Cell::new(0)),
            encyclopedia: None,
            miyoushe: Rc::new(crate::launcher::NoopMiyoushePort),
            next_token: Rc::new(Cell::new(1)),
            pending: Rc::new(RefCell::new(None)),
            preview: Rc::new(RefCell::new(None)),
            sync: Rc::new(RefCell::new(SyncState::default())),
            triage_cache: Rc::new(RefCell::new(TriageCache::default())),
            enhance_cache: Rc::new(RefCell::new(EnhanceCache::default())),
            #[cfg(feature = "fixture")]
            observers: crate::bridge_observers::BridgeObservers::default(),
        })
}

fn danger_snapshot(message: impl AsRef<str>) -> NoticeSnapshot {
    danger(message).snapshot()
}
fn reset_triage_settings_for(db: &LocalDb, uid: &str) -> Result<TriageSettings, String> {
    genshin_go_core::artifact::delete_triage_settings(db, uid)
        .map_err(|error| format!("无法重置整理设置：{}", local_db(&error)))?;
    Ok(TriageSettings::default())
}

fn parse_category(value: &str) -> DisplayCategory {
    match value {
        "artifacts" => DisplayCategory::Artifacts,
        "materials" => DisplayCategory::Materials,
        _ => DisplayCategory::Weapons,
    }
}

fn parse_order(value: &str, category: DisplayCategory) -> Order {
    let order = match value {
        "name" => Order::Name,
        "level" => Order::Level,
        "quantity" => Order::Quantity,
        _ => Order::Rarity,
    };
    if category.orders().contains(&order) {
        order
    } else {
        Order::Rarity
    }
}

/// TSX-facing inventory snapshot and import bridge.
#[module]
pub struct InventoryBridge;

impl DisplayCategory {
    const ALL: [Self; 3] = [Self::Weapons, Self::Artifacts, Self::Materials];

    const fn key(self) -> &'static str {
        match self {
            Self::Weapons => "weapons",
            Self::Artifacts => "artifacts",
            Self::Materials => "materials",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Weapons => "武器",
            Self::Artifacts => "圣遗物",
            Self::Materials => "材料",
        }
    }

    const fn bit(self) -> u8 {
        match self {
            Self::Weapons => WEAPONS,
            Self::Artifacts => ARTIFACTS,
            Self::Materials => MATERIALS,
        }
    }

    const fn encyclopedia_category(self) -> EncyclopediaCategory {
        match self {
            Self::Weapons => EncyclopediaCategory::Weapons,
            Self::Artifacts => EncyclopediaCategory::ArtifactSets,
            Self::Materials => EncyclopediaCategory::Materials,
        }
    }

    const fn orders(self) -> &'static [Order] {
        match self {
            Self::Weapons | Self::Artifacts => &[Order::Rarity, Order::Name, Order::Level],
            Self::Materials => &[Order::Rarity, Order::Name, Order::Quantity],
        }
    }

    fn orders_projection(self) -> Vec<InventoryOrderOption> {
        self.orders()
            .iter()
            .map(|order| InventoryOrderOption {
                key: order.key().to_owned(),
                label: order.label().to_owned(),
                test_id: order.test_id().to_owned(),
            })
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DisplayCategory {
    Weapons,
    Artifacts,
    Materials,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Rarity,
    Name,
    Level,
    Quantity,
}

impl Order {
    const fn key(self) -> &'static str {
        match self {
            Self::Rarity => "rarity",
            Self::Name => "name",
            Self::Level => "level",
            Self::Quantity => "quantity",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Rarity => "品质",
            Self::Name => "名称",
            Self::Level => "等级",
            Self::Quantity => "数量",
        }
    }

    const fn test_id(self) -> &'static str {
        match self {
            Self::Rarity => "inventory-sort-rarity",
            Self::Name => "inventory-sort-name",
            Self::Level => "inventory-sort-level",
            Self::Quantity => "inventory-sort-quantity",
        }
    }
}

fn source_label(source: &str) -> &'static str {
    match source {
        "Genshin-Go" => "内置抓包",
        "米游社养成计算器" => "米游社材料同步",
        _ => "导入的背包快照文件",
    }
}

fn capture_display(raw: &str) -> String {
    snapshot_time_from_raw(raw)
        .map_or_else(|| CaptureTime::format_display(raw), |time| time.display)
}

fn categories_label(coverage: u8) -> String {
    DisplayCategory::ALL
        .into_iter()
        .filter(|category| coverage & category.bit() != 0)
        .map(DisplayCategory::label)
        .collect::<Vec<_>>()
        .join("、")
}

struct Row {
    index: usize,
    key: String,
    name: String,
    subtitle: String,
    detail: String,
    type_label: String,
    tag: &'static str,
    kind: &'static str,
    rarity: u8,
    level: u8,
    quantity: u32,
    icon: Option<InventoryIconRequest>,
    link: Option<InventoryLinkRef>,
    missing_text: Option<&'static str>,
    artifact: Option<InventoryArtifactDetail>,
    slot_key: Option<String>,
    slot_label: Option<String>,
    set_key: Option<String>,
    main_stat_text: Option<String>,
    locked: bool,
    equipped: bool,
    owner_key: Option<String>,
    owner_name: Option<String>,
    owner_icon: Option<InventoryIconRequest>,
}

#[derive(Default)]
struct BrowseFilters {
    rarity: Option<u8>,
    slot: Option<String>,
    set: Option<String>,
    weapon_type: Option<String>,
    locked: Option<bool>,
    equipped: Option<bool>,
}

impl BrowseFilters {
    fn from_request(request: &InventoryBrowseRequest) -> Self {
        let text = |value: Option<&str>| {
            value
                .map(str::trim)
                .filter(|value| !value.is_empty() && *value != "all")
                .map(str::to_owned)
        };
        let rarity = request
            .rarity
            .and_then(|value| u8::try_from(value).ok())
            .filter(|value| (1..=5).contains(value));
        let state = |value: Option<&str>, yes: &str, no: &str| match value {
            Some(value) if value == yes => Some(true),
            Some(value) if value == no => Some(false),
            _ => None,
        };
        Self {
            rarity,
            slot: text(request.slot.as_deref()),
            set: text(request.set.as_deref()),
            weapon_type: text(request.weapon_type.as_deref()),
            locked: state(request.locked.as_deref(), "locked", "unlocked"),
            equipped: state(request.equipped.as_deref(), "equipped", "unequipped"),
        }
    }

    fn is_active(&self) -> bool {
        self.rarity.is_some()
            || self.slot.is_some()
            || self.set.is_some()
            || self.weapon_type.is_some()
            || self.locked.is_some()
            || self.equipped.is_some()
    }

    fn matches(&self, row: &Row) -> bool {
        if self.rarity.is_some_and(|rarity| row.rarity != rarity) {
            return false;
        }
        if self
            .slot
            .as_deref()
            .is_some_and(|slot| row.slot_key.as_deref() != Some(slot))
        {
            return false;
        }
        if self.set.as_deref().is_some_and(|set| row.key != set) {
            return false;
        }
        if self
            .weapon_type
            .as_deref()
            .is_some_and(|weapon_type| row.type_label != weapon_type)
        {
            return false;
        }
        if self.locked.is_some_and(|locked| row.locked != locked) {
            return false;
        }
        if self
            .equipped
            .is_some_and(|equipped| row.equipped != equipped)
        {
            return false;
        }
        true
    }
}

fn row_projection(row: &Row, position: usize) -> InventoryRow {
    InventoryRow {
        position,
        index: row.index,
        kind: row.kind.to_owned(),
        key: row.key.clone(),
        name: row.name.clone(),
        subtitle: row.subtitle.clone(),
        detail: row.detail.clone(),
        type_label: row.type_label.clone(),
        tag: row.tag.to_owned(),
        rarity: u32::from(row.rarity),
        level: u32::from(row.level),
        quantity: row.quantity,
        icon: row.icon.clone(),
        link: row.link.clone(),
        missing_text: row.missing_text.map(str::to_owned),
        artifact: row.artifact.clone(),
        slot_key: row.slot_key.clone(),
        slot_label: row.slot_label.clone(),
        set_key: row.set_key.clone(),
        main_stat_text: row.main_stat_text.clone(),
        locked: row.locked,
        equipped: row.equipped,
        owner_key: row.owner_key.clone(),
        owner_name: row.owner_name.clone(),
        owner_icon: row.owner_icon.clone(),
        title_test_id: format!("inventory-{}-title-{position}", row.kind),
        subtitle_test_id: format!("inventory-{}-subtitle-{position}", row.kind),
        detail_test_id: format!("inventory-{}-detail-{position}", row.kind),
        card_test_id: format!("inventory-{}-card-{position}", row.kind),
        icon_test_id: format!("inventory-{}-icon-{position}", row.kind),
    }
}

fn matches(row: &Row, category: DisplayCategory, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let lowered = query.to_lowercase();
    let name = row.name.to_lowercase();
    let key = row.key.to_lowercase();
    name.contains(&lowered)
        || key.contains(&lowered)
        || row.type_label.contains(query)
        || category.label().contains(query)
        || row.subtitle.contains(query)
        || row.detail.contains(query)
        || row.rarity.to_string() == query
        || format!("{}星", row.rarity) == query
}

fn sort_rows(indices: &mut [usize], rows: &[Row], order: Order) {
    indices.sort_by(|&first, &second| {
        let (first, second) = (&rows[first], &rows[second]);
        let by_name = || first.name.cmp(&second.name);
        match order {
            Order::Rarity => second.rarity.cmp(&first.rarity).then_with(by_name),
            Order::Name => by_name(),
            Order::Level => second.level.cmp(&first.level).then_with(by_name),
            Order::Quantity => second.quantity.cmp(&first.quantity).then_with(by_name),
        }
    });
}

fn resolve_entry(data: Option<&Data>, key: &str, category: DisplayCategory) -> Option<EntryRef> {
    let data = data?;
    item_icon::resolve_item_entry(data, category.encyclopedia_category(), key)
}

fn resolved(
    data: Option<&Data>,
    key: &str,
    category: DisplayCategory,
) -> (String, Option<EntryRef>) {
    resolve_entry(data, key, category).map_or_else(
        || ("未识别的物品".to_owned(), None),
        |entry| {
            let name = data.map_or_else(String::new, |data| data.name(entry).to_owned());
            (name, Some(entry))
        },
    )
}

fn rarity_of(data: Option<&Data>, target: Option<EntryRef>) -> u8 {
    let (Some(data), Some(entry)) = (data, target) else {
        return 0;
    };
    data.rarity(entry)
        .map_or(0, genshin_go_core::encyclopedia::entities::Rarity::value)
}

fn weapon_type_label(weapon_type: crate::encyclopedia::entities::WeaponType) -> &'static str {
    match weapon_type {
        crate::encyclopedia::entities::WeaponType::Sword => "单手剑",
        crate::encyclopedia::entities::WeaponType::Claymore => "双手剑",
        crate::encyclopedia::entities::WeaponType::Polearm => "长柄武器",
        crate::encyclopedia::entities::WeaponType::Bow => "弓",
        crate::encyclopedia::entities::WeaponType::Catalyst => "法器",
    }
}

fn icon_projection(
    data: Option<&Data>,
    target: Option<EntryRef>,
    kind: &'static str,
    key: &str,
    slot: Option<&str>,
) -> Option<InventoryIconRequest> {
    let (data, entry) = (data?, target?);
    if kind == "artifact" {
        item_icon::entry_icon_url_for_slot(data, entry, slot)?;
    } else {
        item_icon::entry_icon_url(data, entry)?;
    }
    let category = match kind {
        "weapon" => "weapons",
        "artifact" => "artifact-sets",
        _ => "materials",
    };
    Some(InventoryIconRequest {
        category: category.to_owned(),
        key: key.to_owned(),
        slot: slot.map(str::to_owned),
    })
}

fn link_projection(
    data: Option<&Data>,
    target: Option<EntryRef>,
    kind: &str,
    index: usize,
) -> Option<InventoryLinkRef> {
    let (data, entry) = (data?, target?);
    let slug = data.slug(entry).clone();
    let name = data.name(entry).to_owned();
    Some(InventoryLinkRef {
        category: entry.category().key().to_owned(),
        slug: slug.clone(),
        name: name.clone(),
        trail_name: name,
        test_id: format!("inventory-{kind}-link-{}-{index}", data.slug(entry)),
    })
}

fn character_projection(
    data: Option<&Data>,
    owner: Option<&str>,
) -> (Option<String>, Option<String>, Option<InventoryIconRequest>) {
    let Some(owner) = owner.map(str::trim).filter(|value| !value.is_empty()) else {
        return (None, None, None);
    };
    let Some(data) = data else {
        return (Some(owner.to_owned()), Some("已装备角色".to_owned()), None);
    };
    let Some(entry) = item_icon::resolve_item_entry(data, EncyclopediaCategory::Characters, owner)
    else {
        return (Some(owner.to_owned()), Some("已装备角色".to_owned()), None);
    };
    let key = data.character(entry).map_or_else(
        || owner.to_owned(),
        |character| character.key.as_str().to_owned(),
    );
    let name = data.name(entry).to_owned();
    let icon = item_icon::character_icon_url(data, entry, None).map(|_| InventoryIconRequest {
        category: "characters".to_owned(),
        key: key.clone(),
        slot: None,
    });
    (Some(key), Some(name), icon)
}

fn character_icon_for_key(data: Option<&Data>, key: &str) -> Option<InventoryIconRequest> {
    character_projection(data, Some(key)).2
}

fn collect_rows(inventory: &Inventory, category: DisplayCategory, data: Option<&Data>) -> Vec<Row> {
    match category {
        DisplayCategory::Weapons => inventory
            .weapons
            .iter()
            .enumerate()
            .map(|(index, weapon)| weapon_row(weapon, index, data))
            .collect(),
        DisplayCategory::Artifacts => inventory
            .artifacts
            .iter()
            .enumerate()
            .map(|(index, artifact)| artifact_row(artifact, index, data))
            .collect(),
        DisplayCategory::Materials => inventory
            .materials
            .iter()
            .enumerate()
            .map(|(index, (key, amount))| material_row(key, *amount, index, data))
            .collect(),
    }
}

fn weapon_row(weapon: &Weapon, index: usize, data: Option<&Data>) -> Row {
    let category = DisplayCategory::Weapons;
    let (name, target) = resolved(data, &weapon.key, category);
    let rarity = rarity_of(data, target);
    let type_label = data
        .zip(target)
        .and_then(|(data, entry)| data.weapon(entry))
        .map_or("武器", |weapon| weapon_type_label(weapon.weapon_type))
        .to_owned();
    let subtitle = format!(
        "等级 {} · 突破 {} · 精炼 {}",
        weapon.level, weapon.ascension, weapon.refinement
    );
    let owner = weapon.location.as_deref().filter(|owner| !owner.is_empty());
    let (owner_key, owner_name, owner_icon) = character_projection(data, owner);
    let detail = owner_name.as_ref().map_or_else(
        || {
            if weapon.lock == Some(true) {
                "未装备 · 已锁定".to_owned()
            } else {
                "未装备".to_owned()
            }
        },
        |owner| format!("装备于 {owner}"),
    );
    let icon = icon_projection(data, target, "weapon", &weapon.key, None);
    let link = link_projection(data, target, "weapon", index);
    Row {
        index,
        key: weapon.key.clone(),
        name,
        subtitle,
        detail,
        type_label,
        tag: "武器",
        kind: "weapon",
        rarity,
        level: weapon.level,
        quantity: 0,
        icon,
        link,
        missing_text: target.map_or(Some("暂无对应资料"), |_| None),
        artifact: None,
        slot_key: None,
        slot_label: None,
        set_key: None,
        main_stat_text: None,
        locked: weapon.lock == Some(true),
        equipped: owner_key.is_some(),
        owner_key,
        owner_name,
        owner_icon,
    }
}

fn artifact_value_text(key: &str, value: f64) -> String {
    let unit = if key.ends_with('_') { "%" } else { "" };
    if key.ends_with('_') {
        format!("{value:.1}{unit}")
    } else if (value.fract()).abs() < 1e-6 {
        format!("{value:.0}{unit}")
    } else {
        format!("{value:.2}{unit}")
    }
}

fn artifact_detail_projection(artifact: &Artifact) -> InventoryArtifactDetail {
    let initial = crate::inventory::exact_initial_substat_count(artifact);
    let substats = artifact
        .substats
        .iter()
        .filter(|stat| !stat.key.trim().is_empty() && stat.value > 0.0)
        .map(|stat| {
            let label = stat_label(&stat.key);
            let value = artifact_value_text(&stat.key, stat.value);
            let growth_count =
                (!stat.rolls.is_empty()).then(|| u32::try_from(stat.rolls.len()).unwrap_or(0));
            let text = match growth_count {
                Some(count) => format!("{label} {value} · 成长 {count} 次"),
                None => format!("{label} {value}"),
            };
            InventoryArtifactSubstatDetail {
                key: stat.key.clone(),
                label: label.to_owned(),
                value,
                growth_count,
                text,
            }
        })
        .collect::<Vec<_>>();
    let unactivated = artifact
        .unactivated_substats
        .iter()
        .filter(|stat| !stat.key.trim().is_empty() && stat.value > 0.0)
        .map(|stat| {
            let label = stat_label(&stat.key);
            let value = artifact_value_text(&stat.key, stat.value);
            InventoryArtifactSubstatDetail {
                key: stat.key.clone(),
                label: label.to_owned(),
                value: value.clone(),
                growth_count: None,
                text: format!("待激活 {label} {value}"),
            }
        })
        .collect::<Vec<_>>();
    InventoryArtifactDetail {
        initial_label: initial.map(|count| format!("初始 {count} 词条")),
        substats,
        unactivated,
    }
}

fn artifact_row(artifact: &Artifact, index: usize, data: Option<&Data>) -> Row {
    let category = DisplayCategory::Artifacts;
    let (name, target) = resolved(data, &artifact.set_key, category);
    let subtitle = format!(
        "{} · {} 星 · +{}",
        slot_label(&artifact.slot_key),
        artifact.rarity,
        artifact.level
    );
    let main_stat = enhance_main_stat_text(&artifact.main_stat_key);
    let mut detail = format!("主词条 {main_stat}");
    let owner = artifact
        .location
        .as_deref()
        .filter(|owner| !owner.is_empty());
    let (owner_key, owner_name, owner_icon) = character_projection(data, owner);
    if let Some(owner) = &owner_name {
        detail.push_str(" · 装备于 ");
        detail.push_str(owner);
    }
    if artifact.lock == Some(true) {
        detail.push_str(" · 已锁定");
    }
    let icon = icon_projection(
        data,
        target,
        "artifact",
        &artifact.set_key,
        Some(&artifact.slot_key),
    );
    let link = link_projection(data, target, "artifact", index);
    Row {
        index,
        key: artifact.set_key.clone(),
        name,
        subtitle,
        detail,
        type_label: slot_label(&artifact.slot_key).to_owned(),
        tag: "圣遗物",
        kind: "artifact",
        rarity: artifact.rarity,
        level: artifact.level,
        quantity: 0,
        icon,
        link,
        missing_text: target.map_or(Some("暂无对应资料"), |_| None),
        artifact: Some(artifact_detail_projection(artifact)),
        slot_key: Some(artifact.slot_key.clone()),
        slot_label: Some(slot_label(&artifact.slot_key).to_owned()),
        set_key: Some(artifact.set_key.clone()),
        main_stat_text: Some(main_stat),
        locked: artifact.lock == Some(true),
        equipped: owner_key.is_some(),
        owner_key,
        owner_name,
        owner_icon,
    }
}

fn material_row(key: &str, amount: u32, index: usize, data: Option<&Data>) -> Row {
    let category = DisplayCategory::Materials;
    let (name, target) = resolved(data, key, category);
    let rarity = rarity_of(data, target);
    let type_label = data
        .zip(target)
        .and_then(|(data, entry)| data.material(entry))
        .map_or("材料", |material| material.category_text.as_str())
        .to_owned();
    let icon = icon_projection(data, target, "material", key, None);
    let link = link_projection(data, target, "material", index);
    Row {
        index,
        key: key.to_owned(),
        name,
        subtitle: format!("数量 {amount}"),
        detail: "背包材料".to_owned(),
        type_label,
        tag: "材料",
        kind: "material",
        rarity,
        level: 0,
        quantity: amount,
        icon,
        link,
        missing_text: target.map_or(Some("暂无对应资料"), |_| None),
        artifact: None,
        slot_key: None,
        slot_label: None,
        set_key: None,
        main_stat_text: None,
        locked: false,
        equipped: false,
        owner_key: None,
        owner_name: None,
        owner_icon: None,
    }
}

fn export_summary_projection(db: &LocalDb, uid: &str) -> Option<InventoryExportSummary> {
    match store::latest_export_inventory(db, uid) {
        Ok(Some((captured_at, inventory, coverage))) => Some(InventoryExportSummary {
            uid: uid.to_owned(),
            weapons: inventory.weapons.len(),
            artifacts: inventory.artifacts.len(),
            materials: inventory.materials.len(),
            coverage: u32::from(coverage),
            coverage_label: categories_label(coverage),
            captured_display: capture_display(&captured_at),
        }),
        Ok(None) | Err(_) => None,
    }
}

fn artifact_set_options(rows: &[Row], data: Option<&Data>) -> Vec<InventorySetOption> {
    let mut options: Vec<(String, String, usize, u8)> = Vec::new();
    for row in rows {
        if row.kind != "artifact" {
            continue;
        }
        if let Some(existing) = options.iter_mut().find(|entry| entry.0 == row.key) {
            existing.2 += 1;
            existing.3 = existing.3.max(row.rarity);
        } else {
            options.push((row.key.clone(), row.name.clone(), 1, row.rarity));
        }
    }
    options.sort_by(|left, right| right.2.cmp(&left.2).then_with(|| left.1.cmp(&right.1)));
    options
        .into_iter()
        .enumerate()
        .map(|(position, (key, label, count, rarity))| {
            let target = resolve_entry(data, &key, DisplayCategory::Artifacts);
            let icon = icon_projection(data, target, "artifact", &key, Some("flower"));
            InventorySetOption {
                test_id: format!("inventory-set-option-{key}"),
                key,
                label,
                count,
                rarity: u32::from(rarity),
                icon,
                position,
            }
        })
        .collect()
}

fn diff_material_projection(
    row: &Row,
    position: usize,
    base: u32,
    target: u32,
    delta: i64,
    test_id: String,
) -> InventoryDiffMaterial {
    InventoryDiffMaterial {
        position,
        index: row.index,
        kind: row.kind.to_owned(),
        key: row.key.clone(),
        name: row.name.clone(),
        subtitle: row.subtitle.clone(),
        detail: row.detail.clone(),
        type_label: row.type_label.clone(),
        tag: row.tag.to_owned(),
        rarity: u32::from(row.rarity),
        level: u32::from(row.level),
        quantity: row.quantity,
        icon: row.icon.clone(),
        link: row.link.clone(),
        missing_text: row.missing_text.map(str::to_owned),
        artifact: row.artifact.clone(),
        slot_key: row.slot_key.clone(),
        slot_label: row.slot_label.clone(),
        set_key: row.set_key.clone(),
        main_stat_text: row.main_stat_text.clone(),
        locked: row.locked,
        equipped: row.equipped,
        owner_key: row.owner_key.clone(),
        owner_name: row.owner_name.clone(),
        owner_icon: row.owner_icon.clone(),
        title_test_id: format!("inventory-{}-title-{position}", row.kind),
        subtitle_test_id: format!("inventory-{}-subtitle-{position}", row.kind),
        detail_test_id: format!("inventory-{}-detail-{position}", row.kind),
        card_test_id: format!("inventory-{}-card-{position}", row.kind),
        icon_test_id: format!("inventory-{}-icon-{position}", row.kind),
        base,
        target,
        delta,
        test_id,
    }
}

fn diff_weapon_projection(row: &Row, position: usize, test_id: String) -> InventoryDiffWeapon {
    InventoryDiffWeapon {
        position,
        index: row.index,
        kind: row.kind.to_owned(),
        key: row.key.clone(),
        name: row.name.clone(),
        subtitle: row.subtitle.clone(),
        detail: row.detail.clone(),
        type_label: row.type_label.clone(),
        tag: row.tag.to_owned(),
        rarity: u32::from(row.rarity),
        level: u32::from(row.level),
        quantity: row.quantity,
        icon: row.icon.clone(),
        link: row.link.clone(),
        missing_text: row.missing_text.map(str::to_owned),
        artifact: row.artifact.clone(),
        slot_key: row.slot_key.clone(),
        slot_label: row.slot_label.clone(),
        set_key: row.set_key.clone(),
        main_stat_text: row.main_stat_text.clone(),
        locked: row.locked,
        equipped: row.equipped,
        owner_key: row.owner_key.clone(),
        owner_name: row.owner_name.clone(),
        owner_icon: row.owner_icon.clone(),
        title_test_id: format!("inventory-{}-title-{position}", row.kind),
        subtitle_test_id: format!("inventory-{}-subtitle-{position}", row.kind),
        detail_test_id: format!("inventory-{}-detail-{position}", row.kind),
        card_test_id: format!("inventory-{}-card-{position}", row.kind),
        icon_test_id: format!("inventory-{}-icon-{position}", row.kind),
        test_id,
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "diff artifact projection carries the row, position, transition metadata and test id"
)]
fn diff_artifact_projection(
    row: &Row,
    position: usize,
    transition_kind: &str,
    old_level: Option<u32>,
    new_level: u32,
    old_substats: Option<u32>,
    new_substats: u32,
    test_id: String,
) -> InventoryDiffArtifact {
    InventoryDiffArtifact {
        position,
        index: row.index,
        kind: row.kind.to_owned(),
        key: row.key.clone(),
        name: row.name.clone(),
        subtitle: row.subtitle.clone(),
        detail: row.detail.clone(),
        type_label: row.type_label.clone(),
        tag: row.tag.to_owned(),
        rarity: u32::from(row.rarity),
        level: u32::from(row.level),
        quantity: row.quantity,
        icon: row.icon.clone(),
        link: row.link.clone(),
        missing_text: row.missing_text.map(str::to_owned),
        artifact: row.artifact.clone(),
        slot_key: row.slot_key.clone(),
        slot_label: row.slot_label.clone(),
        set_key: row.set_key.clone(),
        main_stat_text: row.main_stat_text.clone(),
        locked: row.locked,
        equipped: row.equipped,
        owner_key: row.owner_key.clone(),
        owner_name: row.owner_name.clone(),
        owner_icon: row.owner_icon.clone(),
        title_test_id: format!("inventory-{}-title-{position}", row.kind),
        subtitle_test_id: format!("inventory-{}-subtitle-{position}", row.kind),
        detail_test_id: format!("inventory-{}-detail-{position}", row.kind),
        card_test_id: format!("inventory-{}-card-{position}", row.kind),
        icon_test_id: format!("inventory-{}-icon-{position}", row.kind),
        transition_kind: transition_kind.to_owned(),
        old_level,
        new_level,
        old_substats,
        new_substats,
        test_id,
    }
}

fn material_delta_projection(
    delta: &super::MaterialDelta,
    position: usize,
    data: Option<&Data>,
) -> InventoryDiffMaterial {
    let row = material_row(&delta.key, delta.target, position, data);
    diff_material_projection(
        &row,
        position,
        delta.base,
        delta.target,
        delta.delta(),
        format!("inventory-compare-material-{position}"),
    )
}

#[derive(Default, JsObject)]
struct InventoryDiffProjection {
    base: Option<InventorySnapshotSummary>,
    target: Option<InventorySnapshotSummary>,
    comparable: Option<InventoryDiffComparable>,
    mora: Option<InventoryDiffMaterial>,
    materials: Option<Vec<InventoryDiffMaterial>>,
    new_weapons: Option<Vec<InventoryDiffWeapon>>,
    upgraded_artifacts: Option<Vec<InventoryDiffArtifact>>,
    new_artifacts: Option<Vec<InventoryDiffArtifact>>,
}

#[expect(
    clippy::too_many_lines,
    reason = "one diff projection keeps comparable flags, material rows, weapons and artifact transitions together"
)]
fn diff_projection(diff: &SnapshotDiff, data: Option<&Data>) -> InventoryDiffProjection {
    let materials_comparable =
        diff.base_coverage & MATERIALS != 0 && diff.target_coverage & MATERIALS != 0;
    let weapons_comparable =
        diff.base_coverage & WEAPONS != 0 && diff.target_coverage & WEAPONS != 0;
    let artifacts_comparable =
        diff.base_coverage & ARTIFACTS != 0 && diff.target_coverage & ARTIFACTS != 0;

    let mora = materials_comparable
        .then(|| {
            diff.materials
                .iter()
                .find(|delta| delta.key == "Mora")
                .map(|delta| material_delta_projection(delta, 0, data))
        })
        .flatten();
    let materials = if materials_comparable {
        diff.materials
            .iter()
            .filter(|delta| delta.key != "Mora")
            .enumerate()
            .map(|(position, delta)| material_delta_projection(delta, position, data))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let new_weapons = if weapons_comparable {
        diff.new_weapons
            .iter()
            .enumerate()
            .map(|(position, weapon)| {
                let row = weapon_row(weapon, position, data);
                diff_weapon_projection(
                    &row,
                    position,
                    format!("inventory-compare-weapon-{position}"),
                )
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let mut artifact_index = 0_usize;
    let mut upgraded_artifacts = Vec::new();
    if artifacts_comparable {
        for transition in &diff.upgraded_artifacts {
            let row = artifact_row(&transition.artifact, artifact_index, data);
            upgraded_artifacts.push(diff_artifact_projection(
                &row,
                artifact_index,
                "upgrade",
                Some(u32::from(transition.old_level)),
                u32::from(transition.new_level),
                Some(u32::try_from(transition.old_substats).unwrap_or(0)),
                u32::try_from(transition.new_substats).unwrap_or(0),
                format!("inventory-compare-artifact-{artifact_index}"),
            ));
            artifact_index += 1;
        }
    }
    let mut new_artifacts = Vec::new();
    if artifacts_comparable {
        for artifact in &diff.new_artifacts {
            let row = artifact_row(artifact, artifact_index, data);
            new_artifacts.push(diff_artifact_projection(
                &row,
                artifact_index,
                "new",
                None,
                u32::from(artifact.level),
                None,
                u32::try_from(artifact.substats.len()).unwrap_or(0),
                format!("inventory-compare-artifact-{artifact_index}"),
            ));
            artifact_index += 1;
        }
    }

    InventoryDiffProjection {
        base: Some(InventorySnapshotSummary {
            id: diff.base_id,
            captured_display: capture_display(&diff.base_captured_at),
            source_label: source_label(&diff.base_source).to_owned(),
            coverage: u32::from(diff.base_coverage),
            coverage_label: categories_label(diff.base_coverage),
        }),
        target: Some(InventorySnapshotSummary {
            id: diff.target_id,
            captured_display: capture_display(&diff.target_captured_at),
            source_label: source_label(&diff.target_source).to_owned(),
            coverage: u32::from(diff.target_coverage),
            coverage_label: categories_label(diff.target_coverage),
        }),
        comparable: Some(InventoryDiffComparable {
            materials: materials_comparable,
            weapons: weapons_comparable,
            artifacts: artifacts_comparable,
        }),
        mora,
        materials: Some(materials),
        new_weapons: Some(new_weapons),
        upgraded_artifacts: Some(upgraded_artifacts),
        new_artifacts: Some(new_artifacts),
    }
}

fn status_projection(uid: &str, header: &Header, index: usize) -> InventoryStatusProjection {
    let time = snapshot_time_from_raw(&header.captured_at);
    let stale = time.as_ref().is_some_and(|time| time.stale);
    let kind = match (index, header.coverage) {
        (0, ALL) => "最新完整快照",
        (0, _) => "最新分类快照",
        _ => "历史快照",
    };
    InventoryStatusProjection {
        index,
        id: header.id,
        uid: uid.to_owned(),
        captured_display: time.as_ref().map_or_else(
            || CaptureTime::format_display(&header.captured_at),
            |time| time.display.clone(),
        ),
        captured_relative: time.as_ref().map(|time| time.relative.clone()),
        stale,
        source_label: source_label(&header.source).to_owned(),
        kind: kind.to_owned(),
        coverage: u32::from(header.coverage),
        coverage_label: categories_label(header.coverage),
    }
}

fn history_projection(header: &Header, index: usize) -> InventoryHistoryItem {
    let time = snapshot_time_from_raw(&header.captured_at);
    let display_time = time.as_ref().map_or_else(
        || CaptureTime::format_display(&header.captured_at),
        |time| time.display.clone(),
    );
    let source = source_label(&header.source);
    let label = if index == 0 {
        format!("最新背包快照 · {source} · {display_time}")
    } else {
        format!(
            "旧快照：{display_time} · {source} · {}",
            categories_label(header.coverage)
        )
    };
    InventoryHistoryItem {
        index,
        id: header.id,
        label,
        captured_display: display_time,
        source_label: source.to_owned(),
        coverage: u32::from(header.coverage),
        coverage_label: categories_label(header.coverage),
        is_latest: index == 0,
    }
}

fn sync_projection(bridge: &InventoryState, profile: &Profile) -> InventorySyncProjection {
    let matching = profile
        .active_uid
        .as_deref()
        .zip(profile.account.as_ref())
        .filter(|(uid, account)| *uid == account.uid.as_str());
    match matching {
        None => InventorySyncProjection {
            available: false,
            unavailable_text: Some("当前游戏 UID 与授权账号不一致，无法同步材料。".to_owned()),
            account_uid: None,
            description: None,
            running: false,
            message: None,
        },
        Some((_, account)) => {
            let state = bridge.sync.borrow();
            let message = state
                .message
                .as_ref()
                .filter(|(uid, _)| uid == &account.uid)
                .map(|(_, notice)| notice.snapshot());
            InventorySyncProjection {
                available: true,
                unavailable_text: None,
                account_uid: Some(account.uid.clone()),
                description: Some(String::new()),
                running: state.running,
                message,
            }
        }
    }
}

fn browse_unavailable(message: impl AsRef<str>) -> InventoryBrowseResponse {
    InventoryBrowseResponse {
        available: false,
        error: Some(message.as_ref().to_owned()),
        ..InventoryBrowseResponse::default()
    }
}

/// Returns whether the bridge has a usable database and its display state.
fn snapshot_error(bridge: &InventoryState) -> Option<String> {
    bridge
        .db
        .as_ref()
        .err()
        .map(|error| format!("无法读取背包数据：{}", local_db(error)))
}

fn triage_labels(data: Option<&Data>) -> TriageLabels {
    let mut labels = TriageLabels::default();
    if let Some(data) = data {
        let catalog = data.catalog();
        for character in &catalog.characters {
            labels = labels.with_character(character.key.clone(), character.name.clone());
            for alias in character.good_key_aliases() {
                labels = labels.with_character(alias, character.name.clone());
            }
        }
        for set in &catalog.artifact_sets {
            labels = labels.with_set(set.key.clone(), set.name.clone());
        }
    }
    labels
}

fn resolve_triage_targets(
    db: &LocalDb,
    uid: &str,
    data: Option<&Data>,
) -> Result<Vec<BuildTarget>, String> {
    let saved = genshin_go_core::artifact::list_build_targets(db, uid)?;
    if !saved.is_empty() {
        return Ok(saved);
    }
    let data = data.ok_or_else(|| "游戏资料包尚未就绪".to_owned())?;
    artifact_engine::templates::builtin_templates(data.catalog())
        .map_err(|error| format!("无法载入默认配装目标：{error}"))
}

fn triage_settings_projection(settings: TriageSettings) -> InventoryTriageSettings {
    InventoryTriageSettings {
        protect_four_star: settings.protect_four_star,
        protect_high_level: settings.protect_high_level,
        high_level_min: u32::from(settings.high_level_min),
        protect_equipped: settings.protect_equipped,
    }
}

fn parse_triage_settings_update(
    current: TriageSettings,
    request: &InventoryTriageSettingsUpdate,
) -> Result<TriageSettings, String> {
    let mut next = current;
    if let Some(value) = request.protect_four_star {
        next.protect_four_star = value;
    }
    if let Some(value) = request.protect_high_level {
        next.protect_high_level = value;
    }
    if let Some(value) = request.protect_equipped {
        next.protect_equipped = value;
    }
    if let Some(value) = request.high_level_min {
        let raw = u8::try_from(value)
            .ok()
            .filter(|value| *value <= 20)
            .ok_or_else(|| "高等级保护阈值需在 0 到 20 之间".to_owned())?;
        next.high_level_min = raw;
    }
    next.validate()
        .map_err(|_| "高等级保护阈值需在 0 到 20 之间".to_owned())?;
    Ok(next)
}

fn resolve_artifact_snapshot(
    db: &LocalDb,
    uid: &str,
    selected_index: usize,
) -> Result<(usize, i64), String> {
    let history = store::list(db, uid)?;
    if history.is_empty() {
        return Err("当前游戏 UID 暂无背包快照".to_owned());
    }
    let requested = selected_index.min(history.len().saturating_sub(1));
    let resolved = if requested == 0 {
        history
            .iter()
            .position(|header| header.coverage & ARTIFACTS != 0)
            .and_then(|index| history.get(index).map(|header| (index, header.id)))
    } else {
        history.get(requested).map(|header| (requested, header.id))
    };
    let Some((resolved_index, snapshot_id)) = resolved else {
        return Err("当前快照未包含圣遗物记录".to_owned());
    };
    let Some(header) = history.get(resolved_index) else {
        return Err("当前快照未包含圣遗物记录".to_owned());
    };
    if header.coverage & ARTIFACTS == 0 {
        return Err("当前快照未包含圣遗物记录".to_owned());
    }
    Ok((resolved_index, snapshot_id))
}

fn category_tone(category: TriageCategory) -> &'static str {
    match category {
        TriageCategory::Keep => "positive",
        TriageCategory::SuggestLock => "info",
        TriageCategory::SuggestUnlock => "warning",
        TriageCategory::Material => "neutral",
        TriageCategory::Protected => "accent",
    }
}

fn rule_kind_key(kind: TriageRuleKind) -> &'static str {
    match kind {
        TriageRuleKind::Protection => "protection",
        TriageRuleKind::Quality => "quality",
        TriageRuleKind::SupplyDemand => "supplyDemand",
        TriageRuleKind::SupplyGuarantee => "supplyGuarantee",
        TriageRuleKind::LockState => "lockState",
    }
}

fn parse_triage_filter(value: &str) -> Option<TriageCategory> {
    match value {
        "keep" => Some(TriageCategory::Keep),
        "suggestLock" => Some(TriageCategory::SuggestLock),
        "suggestUnlock" => Some(TriageCategory::SuggestUnlock),
        "material" => Some(TriageCategory::Material),
        "protected" => Some(TriageCategory::Protected),
        _ => None,
    }
}

fn triage_row_projection(
    position: usize,
    index: usize,
    artifact: &artifact_engine::Artifact,
    result: &artifact_engine::TriageResult,
    data: Option<&Data>,
    labels: &TriageLabels,
) -> InventoryTriageRow {
    let category = DisplayCategory::Artifacts;
    let (name, target) = resolved(data, artifact.set_key.as_str(), category);
    let slot_key = artifact.slot.as_key();
    let icon = icon_projection(
        data,
        target,
        "artifact",
        artifact.set_key.as_str(),
        Some(slot_key),
    );
    let link = link_projection(data, target, "artifact", index);
    let rules = result
        .rules
        .iter()
        .map(|rule| InventoryTriageRule {
            kind: rule_kind_key(rule.kind).to_owned(),
            text: rule.text.clone(),
        })
        .collect::<Vec<_>>();
    let protected = result.category == TriageCategory::Protected;
    let target_label = (!protected)
        .then(|| {
            result.character_key.as_ref().map(|key| {
                let character = labels.character_name(key);
                result.purpose.as_deref().map_or_else(
                    || character.clone(),
                    |purpose| format!("{character}·{}", purpose_label(purpose)),
                )
            })
        })
        .flatten();
    let score_text = (!protected)
        .then(|| {
            result.score.map(|score| {
                format!(
                    "评分 {:.1} · 有效词条 {:.2}",
                    score.normalized_score, score.weighted_rolls
                )
            })
        })
        .flatten();
    let lock_text = if artifact.locked {
        "已锁定"
    } else {
        "未锁定"
    };
    let owner = artifact
        .location
        .as_ref()
        .map(artifact_engine::CharacterKey::as_str);
    let (owner_key, owner_name, owner_icon) = character_projection(data, owner);
    let missing_text = target.map_or(Some("暂无对应资料".to_owned()), |_| None);
    InventoryTriageRow {
        position,
        index,
        kind: "artifact".to_owned(),
        key: artifact.set_key.as_str().to_owned(),
        name,
        subtitle: format!(
            "{} · {} 星 · +{} · {lock_text}",
            engine_slot_label(artifact.slot),
            artifact.rarity,
            artifact.level
        ),
        rarity: u32::from(artifact.rarity),
        level: u32::from(artifact.level),
        slot_key: Some(slot_key.to_owned()),
        slot_label: Some(engine_slot_label(artifact.slot).to_owned()),
        set_key: Some(artifact.set_key.as_str().to_owned()),
        main_stat_text: Some(enhance_main_stat_text(artifact.main_stat.as_key())),
        locked: artifact.locked,
        equipped: owner_key.is_some(),
        owner_key,
        owner_name,
        owner_icon,
        artifact: Some(enhance_artifact_detail_projection(artifact)),
        category_key: result.category.key().to_owned(),
        category_label: result.category.label().to_owned(),
        category_tone: category_tone(result.category).to_owned(),
        target_label,
        score_text,
        rules,
        icon,
        link,
        missing_text,
        card_test_id: format!("inventory-triage-card-{position}"),
        title_test_id: format!("inventory-triage-title-{position}"),
        subtitle_test_id: format!("inventory-triage-subtitle-{position}"),
        rules_test_id: format!("inventory-triage-rules-{position}"),
        icon_test_id: format!("inventory-triage-icon-{position}"),
    }
}

struct FilterTargetsProjection {
    items: Vec<InventoryFilterTarget>,
    text: String,
}

fn filter_targets_projection(
    targets: &[artifact_engine::builds::filters::FilterTarget],
    labels: &TriageLabels,
    data: Option<&Data>,
) -> FilterTargetsProjection {
    let label_for = |target: &artifact_engine::builds::filters::FilterTarget| {
        let fallback = labels.character_name(&target.character_key);
        let character_name = data
            .and_then(|data| {
                item_icon::resolve_item_entry(
                    data,
                    EncyclopediaCategory::Characters,
                    target.character_key.as_str(),
                )
                .map(|entry| data.name(entry).to_owned())
            })
            .unwrap_or(fallback);
        (character_name, purpose_label(&target.purpose).clone())
    };
    let items = targets
        .iter()
        .map(|target| {
            let (character_name, role) = label_for(target);
            let label = format!("{character_name}·{role}");
            let icon = character_icon_for_key(data, target.character_key.as_str());
            InventoryFilterTarget {
                target_id: target.target_id.clone(),
                label,
                priority: target.priority,
                character_key: Some(target.character_key.as_str().to_owned()),
                character_name: Some(character_name),
                purpose: Some(target.purpose.clone()),
                purpose_label: Some(role),
                icon,
            }
        })
        .collect::<Vec<_>>();
    let text = items
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>()
        .join("、");
    FilterTargetsProjection { items, text }
}

fn filters_projection(
    plan: &FilterPlan,
    labels: &TriageLabels,
    data: Option<&Data>,
) -> InventoryFilterProjection {
    let sets = plan
        .sets
        .iter()
        .enumerate()
        .map(|(set_position, set)| {
            let set_key = set.set_key.as_ref().map(|key| key.as_str().to_owned());
            let set_label = set
                .set_key
                .as_ref()
                .map_or_else(|| "不限套装".to_owned(), |key| labels.set_name(key));
            let set_target = set_key
                .as_deref()
                .and_then(|key| resolve_entry(data, key, DisplayCategory::Artifacts));
            let set_icon = set_key
                .as_deref()
                .and_then(|key| icon_projection(data, set_target, "artifact", key, Some("flower")));
            let set_rarity = data
                .zip(set_target)
                .and_then(|(data, entry)| data.artifact_set(entry))
                .and_then(|set| set.rarities.iter().map(|rarity| rarity.value()).max())
                .unwrap_or(5);
            let slot_icon = |slot_key: &str| {
                set_key.as_deref().and_then(|key| {
                    icon_projection(data, set_target, "artifact", key, Some(slot_key))
                })
            };
            let slots = set
                .slots
                .iter()
                .enumerate()
                .map(|(slot_position, slot)| {
                    let main_stats = slot
                        .main_stats
                        .iter()
                        .map(|stat| engine_stat_label(*stat).to_owned())
                        .collect::<Vec<_>>();
                    let key_substats = slot
                        .key_substats
                        .iter()
                        .map(|stat| engine_stat_label(*stat).to_owned())
                        .collect::<Vec<_>>();
                    let target_projection = filter_targets_projection(&slot.targets, labels, data);
                    let substat_text = if key_substats.is_empty() {
                        "关键副词条：无".to_owned()
                    } else {
                        format!("关键副词条：{}", key_substats.join("、"))
                    };
                    let slot_key = slot.slot.as_key();
                    InventoryFilterSlot {
                        slot_key: slot_key.to_owned(),
                        slot_label: engine_slot_label(slot.slot).to_owned(),
                        slot_icon: slot_icon(slot_key),
                        main_stats: main_stats.clone(),
                        key_substats,
                        main_text: format!("主词条：{}", main_stats.join(" / ")),
                        substat_text,
                        targets_text: format!("适用角色：{}", target_projection.text),
                        targets: target_projection.items,
                        card_test_id: format!(
                            "inventory-filter-slot-{set_position}-{slot_position}"
                        ),
                    }
                })
                .collect::<Vec<_>>();
            let set_targets = filter_targets_projection(&set.targets, labels, data);
            InventoryFilterSet {
                set_key,
                set_label,
                set_rarity: Some(u32::from(set_rarity)),
                set_icon,
                slots,
                targets_text: format!("适用角色：{}", set_targets.text),
                targets: set_targets.items,
                card_test_id: format!("inventory-filter-set-{set_position}"),
            }
        })
        .collect::<Vec<_>>();
    InventoryFilterProjection {
        target_count: plan.target_count,
        clause_count: plan.clause_count,
        sets,
    }
}

fn build_analysis_projection(
    entry: &CachedAnalysis,
    resolved_index: usize,
    view: &str,
    filter: &str,
    page: usize,
    labels: &TriageLabels,
    data: Option<&Data>,
) -> InventoryArtifactAnalysisResponse {
    let summary = entry.report.summary;
    let summary_options = [
        ("all", "全部", summary.total),
        (
            "suggestLock",
            TriageCategory::SuggestLock.label(),
            summary.suggest_lock,
        ),
        (
            "suggestUnlock",
            TriageCategory::SuggestUnlock.label(),
            summary.suggest_unlock,
        ),
        ("keep", TriageCategory::Keep.label(), summary.keep),
        (
            "material",
            TriageCategory::Material.label(),
            summary.material,
        ),
        (
            "protected",
            TriageCategory::Protected.label(),
            summary.protected,
        ),
    ]
    .into_iter()
    .map(|(key, label, count)| InventoryTriageSummaryOption {
        key: key.to_owned(),
        label: label.to_owned(),
        count,
    })
    .collect::<Vec<_>>();

    let triage = if view == "filters" {
        None
    } else {
        let filter_category = parse_triage_filter(filter);
        let matched = entry
            .report
            .results
            .iter()
            .zip(entry.artifacts.iter())
            .enumerate()
            .filter(|(_, (result, _))| {
                filter_category.is_none_or(|category| result.category == category)
            })
            .collect::<Vec<_>>();
        let total = matched.len();
        let window = PageWindow::new(total, PAGE_SIZE, page);
        let rows = window
            .slice(&matched)
            .iter()
            .enumerate()
            .map(|(offset, (index, (result, artifact)))| {
                triage_row_projection(
                    window.start + offset,
                    *index,
                    artifact,
                    result,
                    data,
                    labels,
                )
            })
            .collect::<Vec<_>>();
        Some(InventoryTriagePage {
            filter: filter.to_owned(),
            total,
            page: window.index,
            page_count: window.pages,
            page_size: PAGE_SIZE,
            rows,
        })
    };
    let filters = if view == "filters" {
        Some(filters_projection(&entry.filters, labels, data))
    } else {
        None
    };
    InventoryArtifactAnalysisResponse {
        available: true,
        error: None,
        uid: Some(entry.uid.clone()),
        selected_index: Some(resolved_index),
        summary: Some(summary_options),
        settings: Some(triage_settings_projection(entry.settings)),
        triage,
        filters,
    }
}

fn target_display_label(
    labels: &TriageLabels,
    summary: &artifact_engine::EnhanceTargetSummary,
) -> String {
    format!(
        "{}·{}",
        labels.character_name(&summary.character_key),
        purpose_label(&summary.purpose)
    )
}

fn prediction_display_label(
    labels: &TriageLabels,
    prediction: &artifact_engine::EnhancePrediction,
) -> String {
    format!(
        "{}·{}",
        labels.character_name(&prediction.character_key),
        purpose_label(&prediction.purpose)
    )
}

fn enhance_main_stat_text(key: &str) -> String {
    if key.ends_with('_') {
        let label = stat_label(key);
        if label.ends_with("百分比") || label.ends_with("加成") || label.ends_with("效率") {
            label.to_owned()
        } else {
            format!("{label}%")
        }
    } else {
        stat_label(key).to_owned()
    }
}

fn enhance_artifact_detail_projection(
    artifact: &artifact_engine::Artifact,
) -> InventoryArtifactDetail {
    let substats = artifact
        .substats
        .iter()
        .filter(|stat| stat.value > 0.0 || !stat.rolls.is_empty())
        .map(|stat| {
            let key = stat.key.as_key();
            let label = stat_label(key);
            let value = artifact_value_text(key, stat.value);
            let growth_count =
                (!stat.rolls.is_empty()).then(|| u32::try_from(stat.rolls.len()).unwrap_or(0));
            let text = match growth_count {
                Some(count) => format!("{label} {value} · 成长 {count} 次"),
                None => format!("{label} {value}"),
            };
            InventoryArtifactSubstatDetail {
                key: key.to_owned(),
                label: label.to_owned(),
                value,
                growth_count,
                text,
            }
        })
        .collect::<Vec<_>>();
    let unactivated = artifact
        .unactivated_substats
        .iter()
        .filter(|stat| !stat.key.as_key().trim().is_empty())
        .map(|stat| {
            let key = stat.key.as_key();
            let label = stat_label(key);
            let value = artifact_value_text(key, stat.value);
            let text = if stat.value > 0.0 {
                format!("待激活 {label} {value}")
            } else {
                format!("待激活 {label}")
            };
            InventoryArtifactSubstatDetail {
                key: key.to_owned(),
                label: label.to_owned(),
                value,
                growth_count: None,
                text,
            }
        })
        .collect::<Vec<_>>();
    let state = artifact.upgrade_state();
    let initial_label = state
        .exact_rolls
        .then(|| format!("初始 {} 词条", state.initial_substat_count));
    InventoryArtifactDetail {
        initial_label,
        substats,
        unactivated,
    }
}

fn parse_enhance_target(request: &InventoryEnhanceRequest) -> Option<String> {
    let value = request.target_id.trim();
    (!value.is_empty() && value != "all").then(|| value.to_owned())
}

fn parse_enhance_sort(request: &InventoryEnhanceRequest) -> EnhanceSort {
    match request.sort.as_str() {
        "probability" => EnhanceSort::Probability,
        _ => EnhanceSort::ExpectedGain,
    }
}

fn parse_excluded_ids(
    request: &InventoryEnhanceRequest,
) -> std::collections::BTreeSet<artifact_engine::ArtifactId> {
    let mut excluded = std::collections::BTreeSet::new();
    for raw in &request.excluded_ids {
        if let Ok(id) = artifact_engine::ArtifactId::new(raw) {
            excluded.insert(id);
        }
    }
    excluded
}

#[expect(
    clippy::too_many_lines,
    reason = "one projection keeps target options, paged rows, labels and artifact detail fields together"
)]
fn build_enhance_projection(
    entry: &CachedEnhancement,
    resolved_index: usize,
    request: &InventoryEnhanceRequest,
    labels: &TriageLabels,
    data: Option<&Data>,
) -> InventoryEnhanceResponse {
    let target_id = parse_enhance_target(request);
    let sort = parse_enhance_sort(request);
    let excluded_ids = parse_excluded_ids(request);
    let page = request.page;
    let query = EnhanceQuery {
        target_id: target_id.clone(),
        sort,
        excluded_ids: excluded_ids.clone(),
        page,
        page_size: PAGE_SIZE,
    };
    let page_result = entry.analysis.query(&query);
    let targets = entry
        .analysis
        .targets
        .iter()
        .map(|summary| {
            let count = entry
                .analysis
                .candidates
                .iter()
                .filter(|candidate| !excluded_ids.contains(&candidate.artifact_id))
                .filter(|candidate| {
                    candidate
                        .predictions
                        .iter()
                        .any(|prediction| prediction.target_id == summary.target_id)
                })
                .count();
            let character_name = labels.character_name(&summary.character_key);
            InventoryEnhanceTarget {
                target_id: summary.target_id.clone(),
                label: target_display_label(labels, summary),
                character_key: summary.character_key.as_str().to_owned(),
                character_name: Some(character_name),
                icon: character_icon_for_key(data, summary.character_key.as_str()),
                purpose: summary.purpose.clone(),
                priority: summary.priority,
                baseline_available: summary.baseline_available,
                baseline_score: summary.baseline_score,
                count,
            }
        })
        .collect::<Vec<_>>();
    let rows_start = page_result.page.saturating_mul(page_result.page_size);
    let rows = page_result
        .candidates
        .iter()
        .enumerate()
        .map(|(offset, candidate)| {
            let position = rows_start + offset;
            let source = entry
                .artifacts
                .iter()
                .enumerate()
                .find(|(_, artifact)| artifact.id == candidate.artifact_id);
            let source_index = source.map_or(position, |(index, _)| index);
            let prediction = target_id
                .as_deref()
                .and_then(|wanted| {
                    candidate
                        .predictions
                        .iter()
                        .find(|prediction| prediction.target_id == wanted)
                })
                .or_else(|| candidate.predictions.first());
            let source_artifact = source.map(|(_, artifact)| artifact);
            let owner = source_artifact
                .and_then(|artifact| artifact.location.as_ref())
                .map(artifact_engine::CharacterKey::as_str);
            let (owner_key, owner_name, owner_icon) = character_projection(data, owner);
            let target_character_key =
                prediction.map(|item| item.character_key.as_str().to_owned());
            let target_character_name =
                prediction.map(|item| labels.character_name(&item.character_key));
            let target_icon = prediction
                .and_then(|item| character_icon_for_key(data, item.character_key.as_str()));
            let (name, target_entry) =
                resolved(data, candidate.set_key.as_str(), DisplayCategory::Artifacts);
            let icon = icon_projection(
                data,
                target_entry,
                "artifact",
                candidate.set_key.as_str(),
                Some(candidate.slot.as_key()),
            );
            let link = link_projection(data, target_entry, "artifact", source_index);
            let detail = source_artifact.map(enhance_artifact_detail_projection);
            let target_labels: Vec<String> = candidate
                .predictions
                .iter()
                .map(|item| prediction_display_label(labels, item))
                .collect();
            let primary_label = prediction.map(|item| prediction_display_label(labels, item));
            let other_labels: Vec<String> =
                primary_label.as_ref().map_or_else(Vec::new, |primary| {
                    let mut others = Vec::new();
                    let mut seen = std::collections::BTreeSet::new();
                    seen.insert(primary.clone());
                    for item in &candidate.predictions {
                        let label = prediction_display_label(labels, item);
                        if seen.insert(label.clone()) {
                            others.push(label);
                        }
                    }
                    others
                });
            let missing_text = target_entry.map_or(Some("暂无对应资料".to_owned()), |_| None);
            InventoryEnhanceRow {
                position,
                index: source_index,
                artifact_id: candidate.artifact_id.as_str().to_owned(),
                kind: "artifact".to_owned(),
                key: candidate.set_key.as_str().to_owned(),
                name,
                subtitle: format!(
                    "{} · {} 星 · +{}",
                    engine_slot_label(candidate.slot),
                    candidate.rarity,
                    candidate.level
                ),
                rarity: u32::from(candidate.rarity),
                level: u32::from(candidate.level),
                slot_key: Some(candidate.slot.as_key().to_owned()),
                slot_label: engine_slot_label(candidate.slot).to_owned(),
                main_stat_text: format!(
                    "主词条 {}",
                    enhance_main_stat_text(candidate.main_stat.as_key())
                ),
                locked: source_artifact.is_some_and(|artifact| artifact.locked),
                equipped: owner_key.is_some(),
                owner_key,
                owner_name,
                owner_icon,
                target_character_key,
                target_character_name,
                target_icon,
                next_checkpoint: u32::from(candidate.next_checkpoint),
                max_level: u32::from(candidate.max_level),
                exact_rolls: candidate.exact_rolls,
                missing_rolls: candidate.missing_rolls,
                starter: prediction.is_some_and(|item| !item.baseline_available),
                improvement_probability: prediction.and_then(|item| item.improvement_probability),
                expected_positive_gain: prediction.and_then(|item| item.expected_positive_gain),
                starter_probability: prediction.and_then(|item| item.starter_probability),
                starter_threshold: prediction.map(|item| item.starter_threshold),
                max_gain: prediction.map_or(0.0, |item| item.max_gain),
                target_label: primary_label,
                other_target_labels: other_labels,
                target_labels,
                artifact: detail,
                icon,
                link,
                missing_text,
                card_test_id: format!("inventory-enhance-card-{position}"),
                title_test_id: format!("inventory-enhance-title-{position}"),
                subtitle_test_id: format!("inventory-enhance-subtitle-{position}"),
                probability_test_id: format!("inventory-enhance-chance-{position}"),
                gain_test_id: format!("inventory-enhance-gain-{position}"),
                checkpoint_test_id: format!("inventory-enhance-checkpoint-{position}"),
                targets_test_id: format!("inventory-enhance-targets-{position}"),
                remove_test_id: format!("inventory-enhance-remove-{position}"),
                icon_test_id: format!("inventory-enhance-icon-{position}"),
            }
        })
        .collect::<Vec<_>>();
    InventoryEnhanceResponse {
        available: true,
        error: None,
        uid: Some(entry.uid.clone()),
        selected_index: Some(resolved_index),
        target_id: Some(target_id.unwrap_or_else(|| "all".to_owned())),
        sort: Some(
            match sort {
                EnhanceSort::ExpectedGain => "expectedGain",
                EnhanceSort::Probability => "probability",
            }
            .to_owned(),
        ),
        targets: Some(targets),
        total: Some(page_result.total),
        page: Some(page_result.page),
        page_count: Some(page_result.page_count),
        page_size: Some(page_result.page_size),
        excluded_count: Some(page_result.excluded_count),
        rows: Some(rows),
    }
}

async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        return handle
            .spawn_blocking(work)
            .await
            .map_err(|error| format!("后台分析任务失败：{error}"));
    }
    let (sender, receiver) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("genshin-go-inventory-analysis".into())
        .spawn(move || {
            let _ = sender.send(work());
        })
        .map_err(|error| format!("无法启动后台分析任务：{error}"))?;
    receiver
        .await
        .map_err(|error| format!("后台分析任务中断：{error}"))
}

fn analysis_triage_error(message: impl AsRef<str>) -> InventoryArtifactAnalysisResponse {
    InventoryArtifactAnalysisResponse {
        available: true,
        error: Some(message.as_ref().to_owned()),
        ..InventoryArtifactAnalysisResponse::default()
    }
}

fn analysis_enhance_error(message: impl AsRef<str>) -> InventoryEnhanceResponse {
    InventoryEnhanceResponse {
        available: true,
        error: Some(message.as_ref().to_owned()),
        ..InventoryEnhanceResponse::default()
    }
}

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module contract methods receive typed request structures by value from TSX"
)]
impl InventoryBridge {
    /// Projects the current inventory snapshot page, history page and sync state.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one projection keeps validation, history, filtering, rows and sync state together"
    )]
    pub(crate) fn browse(request: InventoryBrowseRequest) -> InventoryBrowseResponse {
        let bridge = bridge();
        #[cfg(feature = "fixture")]
        bridge.observers.inventory_browse();
        if let Some(error) = snapshot_error(&bridge) {
            return browse_unavailable(error);
        }
        let Ok(db) = bridge.db.clone() else {
            return browse_unavailable("背包数据服务尚未就绪");
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return browse_unavailable(format!("无法读取本机数据：{}", local_db(&error)));
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return InventoryBrowseResponse {
                available: true,
                uid: None,
                sync: Some(sync_projection(&bridge, &profile)),
                ..InventoryBrowseResponse::default()
            };
        };
        let history = match store::list(&db, &uid) {
            Ok(history) => history,
            Err(error) => {
                return InventoryBrowseResponse {
                    available: true,
                    uid: Some(uid),
                    history_total: Some(0),
                    has_history: Some(false),
                    error: Some(format!("无法读取背包快照：{}", local_db(&error))),
                    sync: Some(sync_projection(&bridge, &profile)),
                    ..InventoryBrowseResponse::default()
                };
            }
        };
        let history_total = history.len();
        let requested_history_page = request.history_page;
        let history_window =
            PageWindow::new(history_total, HISTORY_PAGE_SIZE, requested_history_page);
        let history_page = history_window.index;
        let history_pages = history_window.pages;
        let history_items = history
            .iter()
            .enumerate()
            .skip(history_window.start)
            .take(history_window.end - history_window.start)
            .map(|(index, header)| history_projection(header, index))
            .collect::<Vec<_>>();
        let category = parse_category(if request.category.is_empty() {
            "weapons"
        } else {
            &request.category
        });
        let order = parse_order(
            if request.order.is_empty() {
                "rarity"
            } else {
                &request.order
            },
            category,
        );
        let selected_index = request.selected_index.min(history_total.saturating_sub(1));
        let history_window = InventoryHistoryPage {
            page: history_page,
            page_count: history_pages,
            page_size: HISTORY_PAGE_SIZE,
            total: history_total,
            status: format!("第 {} / {} 页", history_page + 1, history_pages),
            items: history_items,
        };
        if history_total == 0 {
            return InventoryBrowseResponse {
                available: true,
                uid: Some(uid),
                has_history: Some(false),
                history_total: Some(0),
                history: Some(history_window),
                category: Some(category.key().to_owned()),
                orders: Some(category.orders_projection()),
                order: Some(order.key().to_owned()),
                export_summary: None,
                sync: Some(sync_projection(&bridge, &profile)),
                ..InventoryBrowseResponse::default()
            };
        }
        let bit = category.bit();
        let selected_header = if selected_index == 0 {
            history
                .iter()
                .position(|header| header.coverage & bit != 0)
                .map(|index| (&history[index], index))
        } else {
            history
                .get(selected_index)
                .map(|header| (header, selected_index))
        };
        let Some((header, resolved_index)) = selected_header else {
            return InventoryBrowseResponse {
                available: true,
                uid: Some(uid.clone()),
                has_history: Some(true),
                history_total: Some(history_total),
                history: Some(history_window),
                category: Some(category.key().to_owned()),
                orders: Some(category.orders_projection()),
                order: Some(order.key().to_owned()),
                selected_index: Some(selected_index),
                category_records_missing: Some(true),
                missing_text: Some(format!("{}记录尚未采集", category.label())),
                export_summary: export_summary_projection(&db, &uid),
                sync: Some(sync_projection(&bridge, &profile)),
                ..InventoryBrowseResponse::default()
            };
        };
        let status = status_projection(&uid, header, resolved_index);
        if header.coverage & bit == 0 {
            return InventoryBrowseResponse {
                available: true,
                uid: Some(uid.clone()),
                has_history: Some(true),
                history_total: Some(history_total),
                history: Some(history_window),
                category: Some(category.key().to_owned()),
                orders: Some(category.orders_projection()),
                order: Some(order.key().to_owned()),
                selected_index: Some(resolved_index),
                status: Some(status),
                missing_text: Some(format!("此旧快照未包含{}记录", category.label())),
                export_summary: export_summary_projection(&db, &uid),
                sync: Some(sync_projection(&bridge, &profile)),
                ..InventoryBrowseResponse::default()
            };
        }
        let inventory = match store::read(&db, &uid, header.id) {
            Ok(inventory) => inventory,
            Err(error) => {
                return InventoryBrowseResponse {
                    available: true,
                    uid: Some(uid.clone()),
                    has_history: Some(true),
                    history_total: Some(history_total),
                    history: Some(history_window),
                    category: Some(category.key().to_owned()),
                    orders: Some(category.orders_projection()),
                    order: Some(order.key().to_owned()),
                    selected_index: Some(resolved_index),
                    status: Some(status),
                    error: Some(format!("无法读取背包快照：{}", local_db(&error))),
                    export_summary: export_summary_projection(&db, &uid),
                    sync: Some(sync_projection(&bridge, &profile)),
                    ..InventoryBrowseResponse::default()
                };
            }
        };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let rows = collect_rows(&inventory, category, data.as_deref());
        let set_options = if category == DisplayCategory::Artifacts {
            artifact_set_options(&rows, data.as_deref())
        } else {
            Vec::new()
        };
        let query = request.query.trim().to_owned();
        let filters = BrowseFilters::from_request(&request);
        let mut indices = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches(row, category, &query) && filters.matches(row))
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        sort_rows(&mut indices, &rows, order);
        let total = indices.len();
        let page_size = request
            .page_size
            .unwrap_or(PAGE_SIZE)
            .clamp(1, MAX_PAGE_SIZE);
        let requested_page = request.page;
        let window = PageWindow::new(total, page_size, requested_page);
        let page = window.index;
        let page_count = window.pages;
        let page_rows = indices
            .get(window.start..window.end)
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .map(|(offset, &index)| row_projection(&rows[index], window.start + offset))
            .collect::<Vec<_>>();
        let no_match = !query.is_empty() || filters.is_active();
        let empty_kind = if total == 0 {
            Some(if no_match { "no-match" } else { "no-records" }.to_owned())
        } else {
            None
        };
        let empty_title = if total == 0 {
            Some(if no_match {
                format!("没有符合条件的{}", category.label())
            } else {
                format!("此快照无{}记录", category.label())
            })
        } else {
            None
        };
        let summary = if total == 0 {
            None
        } else {
            Some(format!(
                "{} · 共 {} 项 · 第 {}/{} 页 · {}",
                category.label(),
                total,
                page + 1,
                page_count,
                order.label()
            ))
        };
        InventoryBrowseResponse {
            available: true,
            uid: Some(uid.clone()),
            has_history: Some(true),
            history_total: Some(history_total),
            history: Some(history_window),
            category: Some(category.key().to_owned()),
            category_label: Some(category.label().to_owned()),
            orders: Some(category.orders_projection()),
            order: Some(order.key().to_owned()),
            selected_index: Some(resolved_index),
            status: Some(status),
            summary,
            total: Some(total),
            page: Some(page),
            page_count: Some(page_count),
            page_size: Some(page_size),
            rows: Some(page_rows),
            set_options: Some(set_options),
            empty_kind,
            empty_title,
            empty_message: None,
            export_summary: export_summary_projection(&db, &uid),
            sync: Some(sync_projection(&bridge, &profile)),
            ..InventoryBrowseResponse::default()
        }
    }

    /// Computes paged artifact triage rows and merged filter rules off the UI
    /// thread, caching one bounded analysis per `(uid, snapshot_id)`.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one async projection coordinates snapshot resolution, cached analysis, settings and paging"
    )]
    pub(crate) async fn triage(
        request: InventoryTriageRequest,
    ) -> InventoryArtifactAnalysisResponse {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return analysis_triage_error(error);
        }
        let Ok(db) = bridge.db.clone() else {
            return analysis_triage_error("背包数据服务尚未就绪");
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return analysis_triage_error(format!("无法读取本机数据：{}", local_db(&error)));
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return InventoryArtifactAnalysisResponse {
                available: true,
                ..InventoryArtifactAnalysisResponse::default()
            };
        };
        let selected_index = request.selected_index;
        let view = if request.view == "filters" {
            "filters"
        } else {
            "triage"
        };
        let filter = if request.filter.is_empty() {
            "all".to_owned()
        } else {
            request.filter.clone()
        };
        let page = request.page;
        let (resolved_index, snapshot_id) =
            match resolve_artifact_snapshot(&db, &uid, selected_index) {
                Ok(resolved) => resolved,
                Err(error) => {
                    return analysis_triage_error(format!(
                        "无法读取背包快照：{}",
                        local_db(&error)
                    ));
                }
            };
        let settings = match genshin_go_core::artifact::load_triage_settings(&db, &uid) {
            Ok(settings) => settings,
            Err(error) => {
                return analysis_triage_error(format!("无法读取整理设置：{}", local_db(&error)));
            }
        };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let targets = match resolve_triage_targets(&db, &uid, data.as_deref()) {
            Ok(targets) => targets,
            Err(error) => {
                return analysis_triage_error(format!("无法载入配装目标：{}", local_db(&error)));
            }
        };
        let labels = triage_labels(data.as_deref());
        let cached = {
            let cache = bridge.triage_cache.borrow();
            cache.get(&uid, snapshot_id, settings).map(|entry| {
                build_analysis_projection(
                    entry,
                    resolved_index,
                    view,
                    &filter,
                    page,
                    &labels,
                    data.as_deref(),
                )
            })
        };
        if let Some(value) = cached {
            return value;
        }
        let db_clone = db.clone();
        let uid_clone = uid.clone();
        let targets_clone = targets.clone();
        let labels_clone = labels.clone();
        let computed = run_blocking(move || {
            analysis::analyze_snapshot(
                &db_clone,
                &uid_clone,
                snapshot_id,
                &targets_clone,
                settings,
                &labels_clone,
            )
        })
        .await;
        let computed = match computed {
            Ok(Ok(computed)) => computed,
            Ok(Err(error)) => {
                return analysis_triage_error(format!("无法计算整理结果：{}", local_db(&error)));
            }
            Err(error) => return analysis_triage_error(error),
        };
        let estimated_bytes =
            analysis::estimate_bytes(&computed.artifacts, &computed.report, &computed.filters);
        let entry = CachedAnalysis {
            uid: uid.clone(),
            snapshot_id,
            settings,
            artifacts: computed.artifacts,
            report: computed.report,
            filters: computed.filters,
            estimated_bytes,
        };
        let projection = build_analysis_projection(
            &entry,
            resolved_index,
            view,
            &filter,
            page,
            &labels,
            data.as_deref(),
        );
        bridge.triage_cache.borrow_mut().insert(entry);
        projection
    }

    /// Computes paged enhancement recommendations off the UI thread, caching one
    /// bounded analysis per `(uid, snapshot_id)` and applying session exclusions
    /// without touching inventory or lock state.
    #[must_use]
    pub(crate) async fn enhance(request: InventoryEnhanceRequest) -> InventoryEnhanceResponse {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return analysis_enhance_error(error);
        }
        let Ok(db) = bridge.db.clone() else {
            return analysis_enhance_error("背包数据服务尚未就绪");
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return analysis_enhance_error(format!("无法读取本机数据：{}", local_db(&error)));
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return InventoryEnhanceResponse {
                available: true,
                ..InventoryEnhanceResponse::default()
            };
        };
        let selected_index = request.selected_index;
        let (resolved_index, snapshot_id) =
            match resolve_artifact_snapshot(&db, &uid, selected_index) {
                Ok(resolved) => resolved,
                Err(error) => {
                    return analysis_enhance_error(format!(
                        "无法读取背包快照：{}",
                        local_db(&error)
                    ));
                }
            };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let targets = match resolve_triage_targets(&db, &uid, data.as_deref()) {
            Ok(targets) => targets,
            Err(error) => {
                return analysis_enhance_error(format!("无法载入配装目标：{}", local_db(&error)));
            }
        };
        let labels = triage_labels(data.as_deref());
        let cached = {
            let cache = bridge.enhance_cache.borrow();
            cache.get(&uid, snapshot_id).map(|entry| {
                build_enhance_projection(entry, resolved_index, &request, &labels, data.as_deref())
            })
        };
        if let Some(value) = cached {
            return value;
        }
        let db_clone = db.clone();
        let uid_clone = uid.clone();
        let targets_clone = targets.clone();
        let computed = run_blocking(move || {
            analysis::analyze_enhance_snapshot(&db_clone, &uid_clone, snapshot_id, &targets_clone)
        })
        .await;
        let computed = match computed {
            Ok(Ok(computed)) => computed,
            Ok(Err(error)) => {
                return analysis_enhance_error(format!("无法计算强化推荐：{}", local_db(&error)));
            }
            Err(error) => return analysis_enhance_error(error),
        };
        let estimated_bytes =
            analysis::estimate_enhance_bytes(&computed.artifacts, &computed.analysis);
        let entry = CachedEnhancement {
            uid: uid.clone(),
            snapshot_id,
            artifacts: computed.artifacts,
            analysis: computed.analysis,
            estimated_bytes,
        };
        let projection =
            build_enhance_projection(&entry, resolved_index, &request, &labels, data.as_deref());
        bridge.enhance_cache.borrow_mut().insert(entry);
        projection
    }

    /// Persists triage protection switches and the high-level threshold.
    #[must_use]
    pub(crate) fn save_triage_settings(
        request: InventoryTriageSettingsUpdate,
    ) -> InventoryTriageSettingsResponse {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return InventoryTriageSettingsResponse {
                ok: false,
                settings: None,
                message: Some(danger_snapshot(error)),
            };
        }
        let Ok(db) = bridge.db.clone() else {
            return InventoryTriageSettingsResponse {
                ok: false,
                settings: None,
                message: Some(danger_snapshot("背包数据服务尚未就绪")),
            };
        };
        let uid = match db.load_profile() {
            Ok(profile) => profile.active_uid,
            Err(error) => {
                return InventoryTriageSettingsResponse {
                    ok: false,
                    settings: None,
                    message: Some(danger_snapshot(format!(
                        "无法读取本机数据：{}",
                        local_db(&error)
                    ))),
                };
            }
        };
        let Some(uid) = uid else {
            return InventoryTriageSettingsResponse {
                ok: false,
                settings: None,
                message: Some(danger_snapshot("请先选择游戏 UID")),
            };
        };
        let current = match genshin_go_core::artifact::load_triage_settings(&db, &uid) {
            Ok(settings) => settings,
            Err(error) => {
                return InventoryTriageSettingsResponse {
                    ok: false,
                    settings: None,
                    message: Some(danger_snapshot(format!(
                        "无法读取整理设置：{}",
                        local_db(&error)
                    ))),
                };
            }
        };
        let next = match parse_triage_settings_update(current, &request) {
            Ok(settings) => settings,
            Err(error) => {
                return InventoryTriageSettingsResponse {
                    ok: false,
                    settings: None,
                    message: Some(danger_snapshot(error)),
                };
            }
        };
        if let Err(error) = genshin_go_core::artifact::save_triage_settings(&db, &uid, &next) {
            return InventoryTriageSettingsResponse {
                ok: false,
                settings: None,
                message: Some(danger_snapshot(format!(
                    "无法保存整理设置：{}",
                    local_db(&error)
                ))),
            };
        }
        InventoryTriageSettingsResponse {
            ok: true,
            settings: Some(triage_settings_projection(next)),
            message: None,
        }
    }

    /// Restores default triage protection settings for the active UID.
    #[must_use]
    pub(crate) fn reset_triage_settings() -> InventoryTriageSettingsResponse {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return InventoryTriageSettingsResponse {
                ok: false,
                settings: None,
                message: Some(danger_snapshot(error)),
            };
        }
        let Ok(db) = bridge.db.clone() else {
            return InventoryTriageSettingsResponse {
                ok: false,
                settings: None,
                message: Some(danger_snapshot("背包数据服务尚未就绪")),
            };
        };
        let uid = match db.load_profile() {
            Ok(profile) => profile.active_uid,
            Err(error) => {
                return InventoryTriageSettingsResponse {
                    ok: false,
                    settings: None,
                    message: Some(danger_snapshot(format!(
                        "无法读取本机数据：{}",
                        local_db(&error)
                    ))),
                };
            }
        };
        let Some(uid) = uid else {
            return InventoryTriageSettingsResponse {
                ok: false,
                settings: None,
                message: Some(danger_snapshot("请先选择游戏 UID")),
            };
        };
        let settings = match reset_triage_settings_for(&db, &uid) {
            Ok(settings) => settings,
            Err(error) => {
                return InventoryTriageSettingsResponse {
                    ok: false,
                    settings: None,
                    message: Some(danger_snapshot(error)),
                };
            }
        };
        bridge.changes.set(bridge.changes.get().saturating_add(1));
        InventoryTriageSettingsResponse {
            ok: true,
            settings: Some(triage_settings_projection(settings)),
            message: None,
        }
    }

    /// Compares two saved inventory snapshots without writing anything.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one diff entry keeps empty, insufficient-history, error and full projection branches together"
    )]
    pub(crate) fn diff_snapshots(request: InventoryDiffRequest) -> InventoryDiffResponse {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return InventoryDiffResponse {
                available: false,
                error: Some(error),
                ..InventoryDiffResponse::default()
            };
        }
        let Ok(db) = bridge.db.clone() else {
            return InventoryDiffResponse {
                available: false,
                error: Some("背包数据服务尚未就绪".to_owned()),
                ..InventoryDiffResponse::default()
            };
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return InventoryDiffResponse {
                    available: false,
                    error: Some(format!("无法读取本机数据：{}", local_db(&error))),
                    ..InventoryDiffResponse::default()
                };
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return InventoryDiffResponse {
                available: true,
                uid: None,
                enough: Some(false),
                total: Some(0),
                history: Some(Vec::new()),
                sync: Some(sync_projection(&bridge, &profile)),
                ..InventoryDiffResponse::default()
            };
        };
        let history = match store::list(&db, &uid) {
            Ok(history) => history,
            Err(error) => {
                return InventoryDiffResponse {
                    available: false,
                    error: Some(format!("无法读取背包快照：{}", local_db(&error))),
                    ..InventoryDiffResponse::default()
                };
            }
        };
        let total = history.len();
        let history_items = history
            .iter()
            .enumerate()
            .map(|(index, header)| history_projection(header, index))
            .collect::<Vec<_>>();
        if total < 2 {
            return InventoryDiffResponse {
                available: true,
                uid: Some(uid),
                enough: Some(false),
                total: Some(total),
                history: Some(history_items),
                error: None,
                sync: Some(sync_projection(&bridge, &profile)),
                ..InventoryDiffResponse::default()
            };
        }
        let target_id = request.target_id.unwrap_or(history[0].id);
        let base_id = request.base_id.unwrap_or_else(|| history[1].id);
        let diff = match super::diff_snapshots(&db, &uid, base_id, target_id) {
            Ok(diff) => diff,
            Err(error) => {
                return InventoryDiffResponse {
                    available: true,
                    uid: Some(uid),
                    enough: Some(true),
                    total: Some(total),
                    history: Some(history_items),
                    error: Some(error),
                    sync: Some(sync_projection(&bridge, &profile)),
                    ..InventoryDiffResponse::default()
                };
            }
        };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let projection = diff_projection(&diff, data.as_deref());
        InventoryDiffResponse {
            available: true,
            uid: Some(uid),
            enough: Some(true),
            total: Some(total),
            history: Some(history_items),
            base_id: Some(diff.base_id),
            target_id: Some(diff.target_id),
            base: projection.base,
            target: projection.target,
            comparable: projection.comparable,
            mora: projection.mora,
            materials: projection.materials,
            new_weapons: projection.new_weapons,
            upgraded_artifacts: projection.upgraded_artifacts,
            new_artifacts: projection.new_artifacts,
            error: None,
            sync: Some(sync_projection(&bridge, &profile)),
        }
    }

    /// Writes the latest combined inventory snapshot through the system save
    /// dialog using the standard export encoding.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "export keeps profile lookup, empty-snapshot guard, save dialog and result notice together"
    )]
    pub(crate) async fn export_snapshot() -> InventoryExportResponse {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return InventoryExportResponse {
                ok: false,
                status: Some("failed".to_owned()),
                path: None,
                message: Some(danger_snapshot(error)),
                weapons: None,
                artifacts: None,
                materials: None,
            };
        }
        let Ok(db) = bridge.db.clone() else {
            return InventoryExportResponse {
                ok: false,
                status: Some("failed".to_owned()),
                path: None,
                message: Some(danger_snapshot("背包数据服务尚未就绪")),
                weapons: None,
                artifacts: None,
                materials: None,
            };
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return InventoryExportResponse {
                    ok: false,
                    status: Some("failed".to_owned()),
                    path: None,
                    message: Some(danger_snapshot(format!(
                        "无法读取本机数据：{}",
                        local_db(&error)
                    ))),
                    weapons: None,
                    artifacts: None,
                    materials: None,
                };
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return InventoryExportResponse {
                ok: false,
                status: Some("failed".to_owned()),
                path: None,
                message: Some(danger_snapshot("请先选择游戏 UID")),
                weapons: None,
                artifacts: None,
                materials: None,
            };
        };
        let history = match store::list(&db, &uid) {
            Ok(history) => history,
            Err(error) => {
                return InventoryExportResponse {
                    ok: false,
                    status: Some("failed".to_owned()),
                    path: None,
                    message: Some(danger_snapshot(format!(
                        "无法读取背包快照：{}",
                        local_db(&error)
                    ))),
                    weapons: None,
                    artifacts: None,
                    materials: None,
                };
            }
        };
        if history.is_empty() {
            return InventoryExportResponse {
                ok: false,
                status: Some("failed".to_owned()),
                path: None,
                message: Some(danger_snapshot("当前游戏 UID 暂无背包快照")),
                weapons: None,
                artifacts: None,
                materials: None,
            };
        }
        let suffix = format!("背包快照-{uid}.json");
        let picked = pick_save_path(
            SaveDialog::new()
                .title("导出背包快照")
                .file_name(suffix)
                .filter(FileFilter::new("背包快照文件", ["json"])),
        )
        .await;
        let path = match picked {
            Ok(Some(path)) => path,
            Ok(None) => {
                let notice = Notice::info("已取消导出背包快照");
                return InventoryExportResponse {
                    ok: false,
                    status: Some("cancelled".to_owned()),
                    path: None,
                    message: Some(notice.snapshot()),
                    weapons: None,
                    artifacts: None,
                    materials: None,
                };
            }
            Err(error) => {
                log::warn!("选择背包快照保存位置失败：{error}");
                return InventoryExportResponse {
                    ok: false,
                    status: Some("failed".to_owned()),
                    path: None,
                    message: Some(danger_snapshot("无法选择保存位置，请稍后重试。")),
                    weapons: None,
                    artifacts: None,
                    materials: None,
                };
            }
        };
        let db_clone = db.clone();
        let uid_clone = uid.clone();
        let destination = path.clone();
        let result = run_blocking(move || {
            super::export_latest_snapshot(&db_clone, &uid_clone, &destination)
        })
        .await;
        let outcome = match result {
            Ok(Ok(exported)) => Ok(exported),
            Ok(Err(error)) | Err(error) => Err(error),
        };
        match outcome {
            Ok(exported) => {
                let notice =
                    Notice::success(format!("已导出 UID {uid} 的背包快照：{}", path.display()));
                InventoryExportResponse {
                    ok: true,
                    status: Some("saved".to_owned()),
                    path: Some(path.display().to_string()),
                    message: Some(notice.snapshot()),
                    weapons: Some(exported.weapons),
                    artifacts: Some(exported.artifacts),
                    materials: Some(exported.materials),
                }
            }
            Err(error) => {
                log::warn!("导出背包快照失败：{error}");
                InventoryExportResponse {
                    ok: false,
                    status: Some("failed".to_owned()),
                    path: None,
                    message: Some(danger_snapshot(format!("导出背包快照失败：{error}"))),
                    weapons: None,
                    artifacts: None,
                    materials: None,
                }
            }
        }
    }

    /// Shows the system file picker for an inventory snapshot or UIAF file.
    #[must_use]
    pub(crate) async fn pick_file(kind: String) -> InventoryPickResponse {
        let format: &'static str = if kind == "uiaf" {
            "UIAF"
        } else {
            "背包快照文件"
        };
        match crate::archive_json::pick_json_path(format).await {
            Ok(Some(path)) => InventoryPickResponse {
                path: Some(path.to_string_lossy().into_owned()),
                error: None,
            },
            Ok(None) => InventoryPickResponse::default(),
            Err(error) => InventoryPickResponse {
                path: None,
                error: Some(error.clone()),
            },
        }
    }

    /// Reads one inventory snapshot file into a pending import token.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one import reader keeps file validation, archive metadata and captured-time projection together"
    )]
    pub(crate) fn read_import(request: InventoryReadImportRequest) -> InventoryImportReadResponse {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return InventoryImportReadResponse {
                ok: false,
                token: None,
                metadata: None,
                message: Some(danger_snapshot(error)),
            };
        }
        *bridge.pending.borrow_mut() = None;
        *bridge.preview.borrow_mut() = None;
        let path = request.path.trim().trim_matches('"');
        if path.is_empty() {
            let notice = Notice::warning("请先选择背包快照文件");
            return InventoryImportReadResponse {
                ok: false,
                token: None,
                metadata: None,
                message: Some(notice.snapshot()),
            };
        }
        let path_value = Path::new(path);
        let archive = match Archive::read(path_value) {
            Ok(archive) => Rc::new(archive),
            Err(error) => {
                return InventoryImportReadResponse {
                    ok: false,
                    token: None,
                    metadata: None,
                    message: Some(danger_snapshot(error)),
                };
            }
        };
        let token = bridge.next_token.get();
        bridge.next_token.set(token.saturating_add(1));
        let suggested_time = archive.suggested_time(path_value);
        let profile = match bridge.db.as_ref() {
            Ok(db) => match db.load_profile() {
                Ok(profile) => profile,
                Err(error) => {
                    return InventoryImportReadResponse {
                        ok: false,
                        token: None,
                        metadata: None,
                        message: Some(danger_snapshot(error)),
                    };
                }
            },
            Err(error) => {
                return InventoryImportReadResponse {
                    ok: false,
                    token: None,
                    metadata: None,
                    message: Some(danger_snapshot(error)),
                };
            }
        };
        let uids = profile.uids;
        let missing_target = archive
            .uid
            .as_deref()
            .is_some_and(|uid| !profile_uids_contains(&uids, uid));
        let declared_uid = archive.uid.clone();
        let target_label = match archive.uid.as_deref() {
            Some(uid) if uids.iter().any(|candidate| candidate == uid) => {
                format!("文件声明游戏 UID：{uid}")
            }
            Some(uid) => format!("请先创建文件声明的游戏 UID {uid}"),
            None if uids.is_empty() => "请先创建导入目标的游戏 UID".to_owned(),
            None => "文件未声明 UID，请明确选择导入目标".to_owned(),
        };
        let captured = archive.captured_at.as_deref().map(|raw| {
            let display = capture_display(raw);
            match snapshot_time_from_raw(raw) {
                Some(time) => InventoryImportCaptured {
                    display,
                    text: format!("采集时间：{} · {}", time.display, time.relative),
                    relative: Some(time.relative),
                },
                None => InventoryImportCaptured {
                    display: CaptureTime::format_display(raw),
                    relative: None,
                    text: format!("采集时间：{}", CaptureTime::format_display(raw)),
                },
            }
        });
        let counts = InventoryImportCounts {
            weapons: archive.inventory.weapons.len(),
            artifacts: archive.inventory.artifacts.len(),
            materials: archive.inventory.materials.len(),
        };
        let metadata = InventoryImportMetadata {
            token,
            source_label: source_label(&archive.source).to_owned(),
            source_text: format!("来源：{}", source_label(&archive.source)),
            declared_uid,
            uids,
            target_label,
            missing_target,
            coverage: u32::from(archive.coverage),
            coverage_label: categories_label(archive.coverage),
            coverage_text: format!("覆盖类别：{}", categories_label(archive.coverage)),
            partial_coverage: archive.coverage != ALL,
            partial_text: format!(
                "文件包含：{}；其他类别保留。",
                categories_label(archive.coverage)
            ),
            omitted_categories: archive
                .omitted_categories
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            omitted_text: (!archive.omitted_categories.is_empty()).then(|| {
                format!(
                    "文件未列出{}，请核对扫描范围。",
                    archive.omitted_categories.join("、")
                )
            }),
            captured,
            has_captured_at: archive.captured_at.is_some(),
            suggested_time,
            counts,
            timezone: DISPLAY_TIMEZONE.to_owned(),
        };
        let pending = PendingImport {
            token,
            archive: Rc::clone(&archive),
        };
        *bridge.pending.borrow_mut() = Some(pending);
        InventoryImportReadResponse {
            ok: true,
            token: Some(token),
            metadata: Some(metadata),
            message: None,
        }
    }

    /// Computes one import preview without writing anything.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one preview keeps metadata validation, merge diff and warnings together"
    )]
    pub(crate) fn preview_import(
        request: InventoryPreviewImportRequest,
    ) -> InventoryImportPreviewResponse {
        let bridge = bridge();
        let Some(pending) = bridge
            .pending
            .borrow()
            .as_ref()
            .map(|pending| (pending.token, Rc::clone(&pending.archive)))
        else {
            return InventoryImportPreviewResponse {
                ok: false,
                message: Some(danger_snapshot("请先读取背包快照文件")),
                ..InventoryImportPreviewResponse::default()
            };
        };
        let requested_token = request.token.unwrap_or(pending.0);
        if requested_token != pending.0 {
            return InventoryImportPreviewResponse {
                ok: false,
                message: Some(danger_snapshot("背包快照文件已变化，请重新读取")),
                ..InventoryImportPreviewResponse::default()
            };
        }
        let uid = request.uid.as_str();
        let timestamp = request.timestamp.as_str();
        let omitted_confirmed = request.omitted_confirmed;
        let coverage = if omitted_confirmed {
            ALL
        } else {
            pending.1.coverage
        };
        let raw_time = pending.1.captured_at.as_deref().unwrap_or(timestamp);
        let captured_at = match CaptureTime::parse(raw_time) {
            Ok(captured_at) => captured_at,
            Err(error) => {
                return InventoryImportPreviewResponse {
                    ok: false,
                    message: Some(danger_snapshot(error)),
                    ..InventoryImportPreviewResponse::default()
                };
            }
        };
        let Ok(db) = bridge.db.clone() else {
            return InventoryImportPreviewResponse {
                ok: false,
                message: Some(danger_snapshot("背包数据服务尚未就绪")),
                ..InventoryImportPreviewResponse::default()
            };
        };
        let plan = match store::preview(&db, uid, &pending.1, &captured_at, coverage) {
            Ok(plan) => plan,
            Err(error) => {
                return InventoryImportPreviewResponse {
                    ok: false,
                    message: Some(danger_snapshot(error)),
                    ..InventoryImportPreviewResponse::default()
                };
            }
        };
        let inventory = &pending.1.inventory;
        let counts = DisplayCategory::ALL
            .into_iter()
            .filter(|category| plan.coverage & category.bit() != 0)
            .map(|category| match category {
                DisplayCategory::Weapons => format!("武器 {} 件", inventory.weapons.len()),
                DisplayCategory::Artifacts => format!("圣遗物 {} 件", inventory.artifacts.len()),
                DisplayCategory::Materials => format!("材料 {} 种", inventory.materials.len()),
            })
            .collect::<Vec<_>>()
            .join(" · ");
        let current_summary = match plan.replaced.as_slice() {
            [] => None,
            [single] => Some(format!(
                "目标 UID 最新相关快照：{} · {}",
                capture_display(&single.captured_at),
                categories_label(single.coverage)
            )),
            multiple => Some(format!(
                "目标 UID 当前相关快照：{}",
                multiple
                    .iter()
                    .map(|header| {
                        format!(
                            "{}（{}）",
                            capture_display(&header.captured_at),
                            categories_label(header.coverage)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("、")
            )),
        };
        let (effect, effect_text, can_confirm) = match plan.effect {
            ImportEffect::Latest => ("latest", "将覆盖对应类别的最新记录。", true),
            ImportEffect::Historical => ("historical", "旧快照，导入后可在历史中选择。", true),
            ImportEffect::Duplicate => ("duplicate", "这份背包快照已保存。", false),
        };
        let confirm_label = if plan.coverage == ALL {
            "备份并确认完整导入"
        } else {
            "备份并确认导入所含类别"
        };
        let confirm_hint = if plan.coverage == ALL {
            "请确认三类数据完整采集且未筛选装备。"
        } else {
            "请确认文件提供的类别已完整采集。"
        };
        let preview_token = bridge.next_token.get();
        bridge.next_token.set(preview_token.saturating_add(1));
        let pending_token = pending.0;
        let preview_uid = plan.uid.clone();
        let preview_summary = format!("UID {} · {counts}", plan.uid);
        let preview_time = format!("待导入采集时间：{}", capture_display(&captured_at.original));
        *bridge.preview.borrow_mut() = Some(PendingPreview {
            token: preview_token,
            pending_token,
            archive: Rc::clone(&pending.1),
            captured_at,
            plan,
        });
        InventoryImportPreviewResponse {
            ok: true,
            preview_token: Some(preview_token),
            uid: Some(preview_uid),
            summary: Some(preview_summary),
            time_text: Some(preview_time),
            current_summary,
            effect: Some(effect.to_owned()),
            effect_text: Some(effect_text.to_owned()),
            can_confirm: Some(can_confirm),
            confirm_label: Some(confirm_label.to_owned()),
            confirm_hint: Some(confirm_hint.to_owned()),
            message: None,
        }
    }

    /// Backs up the replaced snapshots and commits the previewed import.
    #[must_use]
    pub(crate) fn commit_import(
        request: InventoryCommitImportRequest,
        _cx: &mut ModuleCx,
    ) -> InventoryImportCommitResponse {
        let bridge = bridge();
        let Some(preview) = bridge.preview.borrow_mut().take() else {
            return InventoryImportCommitResponse {
                ok: false,
                message: Some(danger_snapshot("本机历史已变化，请重新预览")),
                backups: None,
                cancelled: None,
            };
        };
        if preview.token != request.preview_token
            || (request.token != 0 && preview.pending_token != request.token)
        {
            return InventoryImportCommitResponse {
                ok: false,
                message: Some(danger_snapshot("本机历史已变化，请重新预览")),
                backups: None,
                cancelled: None,
            };
        }
        let Ok(db) = bridge.db.clone() else {
            return InventoryImportCommitResponse {
                ok: false,
                message: Some(danger_snapshot("背包数据服务尚未就绪")),
                backups: None,
                cancelled: None,
            };
        };
        match store::import(&db, &preview.archive, &preview.captured_at, &preview.plan) {
            Ok(backups) => {
                bridge.changes.set(bridge.changes.get().saturating_add(1));
                if let Some(revision) = bridge.revision {
                    revision.update(|revision| *revision += 1);
                }
                let paths = backups
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join("、");
                let notice = Notice::success(format!(
                    "已导入 UID {} 的背包快照。导入前备份：{paths}",
                    preview.plan.uid,
                ));
                InventoryImportCommitResponse {
                    ok: true,
                    message: Some(notice.snapshot()),
                    backups: Some(
                        backups
                            .iter()
                            .map(|path| path.display().to_string())
                            .collect::<Vec<_>>(),
                    ),
                    cancelled: None,
                }
            }
            Err(error) => InventoryImportCommitResponse {
                ok: false,
                message: Some(danger_snapshot(format!("导入失败：{}", local_db(&error)))),
                backups: None,
                cancelled: None,
            },
        }
    }

    /// Clears any pending import files and previews.
    #[must_use]
    pub(crate) fn cancel_import() -> InventoryMessageResponse {
        let bridge = bridge();
        let had_pending = bridge.pending.borrow_mut().take().is_some()
            || bridge.preview.borrow_mut().take().is_some();
        if had_pending {
            let notice = Notice::info("已取消背包快照导入，本机背包记录未变更");
            InventoryMessageResponse {
                message: Some(notice.snapshot()),
            }
        } else {
            InventoryMessageResponse { message: None }
        }
    }

    /// Synchronizes growth materials through the authorized `MiYouShe` calculator.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "the material sync keeps authorization, revision guards, save and status copy together"
    )]
    pub(crate) async fn sync_materials() -> InventoryImportCommitResponse {
        let bridge = bridge();
        let Ok(db) = bridge.db.clone() else {
            return InventoryImportCommitResponse {
                ok: false,
                message: Some(danger_snapshot("背包数据服务尚未就绪")),
                backups: None,
                cancelled: None,
            };
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return InventoryImportCommitResponse {
                    ok: false,
                    message: Some(danger_snapshot(format!(
                        "无法读取本机数据：{}",
                        local_db(&error)
                    ))),
                    backups: None,
                    cancelled: None,
                };
            }
        };
        let Some(account) = profile.account.clone() else {
            return InventoryImportCommitResponse {
                ok: false,
                message: Some(danger_snapshot("米游社材料同步失败：请先授权米游社账号")),
                backups: None,
                cancelled: None,
            };
        };
        if profile.active_uid.as_deref() != Some(account.uid.as_str()) {
            return InventoryImportCommitResponse {
                ok: false,
                message: Some(danger_snapshot(
                    "米游社材料同步失败：当前浏览 UID 与米游社授权 UID 不一致",
                )),
                backups: None,
                cancelled: None,
            };
        }
        if bridge.sync.borrow().running {
            return InventoryImportCommitResponse {
                ok: false,
                message: Some(danger_snapshot("正在同步养成材料，请稍候")),
                backups: None,
                cancelled: None,
            };
        }
        let grant = match db.grant(GrantScope::VerifiedWeb(&account)) {
            Ok(grant) => grant,
            Err(error) => {
                return InventoryImportCommitResponse {
                    ok: false,
                    message: Some(danger_snapshot(format!(
                        "米游社材料同步失败：{}",
                        local_db(&error)
                    ))),
                    backups: None,
                    cancelled: None,
                };
            }
        };
        let Some(auth) = grant.authorization else {
            let notice = danger("米游社材料同步失败：米游社授权已变化或移除，请先重新检查授权");
            bridge.sync.borrow_mut().message = Some((
                account.uid.clone(),
                Notice::danger("米游社材料同步失败：米游社授权已变化或移除，请先重新检查授权"),
            ));
            return InventoryImportCommitResponse {
                ok: false,
                message: Some(notice.snapshot()),
                backups: None,
                cancelled: None,
            };
        };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let request = crate::launcher::MaterialSyncRequest {
            account: account.clone(),
            web_cookie: auth.cookie_header,
            data,
        };
        let uid = account.uid.clone();
        let starting_revision = bridge.changes.get();
        let starting_generation = {
            let mut state = bridge.sync.borrow_mut();
            state.generation = state.generation.saturating_add(1);
            state.running = true;
            state.message = None;
            state.generation
        };
        let miyoushe = bridge.miyoushe.clone();
        let result = miyoushe.sync_mihoyo_materials(request).await;
        {
            let mut state = bridge.sync.borrow_mut();
            if state.generation != starting_generation {
                return InventoryImportCommitResponse {
                    ok: false,
                    message: None,
                    backups: None,
                    cancelled: Some(true),
                };
            }
            state.running = false;
        }
        if db
            .load_profile()
            .ok()
            .and_then(|profile| profile.account)
            .as_ref()
            != Some(&account)
        {
            let notice = Notice::warning("米游社授权已变化，本次材料同步结果未写入。");
            bridge.sync.borrow_mut().message = Some((uid.clone(), notice.clone()));
            return InventoryImportCommitResponse {
                ok: false,
                message: Some(notice.snapshot()),
                backups: None,
                cancelled: None,
            };
        }
        if bridge.changes.get() != starting_revision {
            let notice = Notice::warning("本机历史已变化，本次材料同步结果未写入，请重新同步。");
            bridge.sync.borrow_mut().message = Some((uid.clone(), notice.clone()));
            return InventoryImportCommitResponse {
                ok: false,
                message: Some(notice.snapshot()),
                backups: None,
                cancelled: None,
            };
        }
        match result {
            Ok(materials) => {
                let count = materials.len();
                let saved = CaptureTime::from_millis(chrono::Utc::now().timestamp_millis())
                    .and_then(|captured| {
                        store::save_synced_materials(
                            &db,
                            &account,
                            &captured,
                            "米游社养成计算器",
                            materials,
                        )
                    });
                match saved {
                    Ok((effect, backups)) => {
                        bridge.changes.set(bridge.changes.get().saturating_add(1));
                        let paths = backups
                            .iter()
                            .map(|path| path.display().to_string())
                            .collect::<Vec<_>>()
                            .join("、");
                        let note = if effect == ImportEffect::Historical {
                            "（已保存为历史快照，本机已有采集时间更晚的材料记录）"
                        } else {
                            ""
                        };
                        let notice = Notice::success(format!(
                            "已从米游社同步 UID {} 的 {count} 种材料{note}。同步前备份：{paths}",
                            account.uid
                        ));
                        bridge.sync.borrow_mut().message = Some((uid, notice.clone()));
                        InventoryImportCommitResponse {
                            ok: true,
                            message: Some(notice.snapshot()),
                            backups: Some(
                                backups
                                    .iter()
                                    .map(|path| path.display().to_string())
                                    .collect::<Vec<_>>(),
                            ),
                            cancelled: None,
                        }
                    }
                    Err(error) => {
                        let notice = danger(format!("保存米游社材料失败：{}", local_db(&error)));
                        bridge.sync.borrow_mut().message = Some((uid, notice.clone()));
                        InventoryImportCommitResponse {
                            ok: false,
                            message: Some(notice.snapshot()),
                            backups: None,
                            cancelled: None,
                        }
                    }
                }
            }
            Err(error) => {
                let notice = danger(format!("米游社材料同步失败：{}", local_db(&error)));
                bridge.sync.borrow_mut().message = Some((uid, notice.clone()));
                InventoryImportCommitResponse {
                    ok: false,
                    message: Some(notice.snapshot()),
                    backups: None,
                    cancelled: None,
                }
            }
        }
    }

    /// Cancels an in-flight `MiYouShe` material sync without writing its result.
    #[must_use]
    pub(crate) fn cancel_sync() -> InventoryMessageResponse {
        let bridge = bridge();
        let active_uid = bridge
            .db
            .as_ref()
            .ok()
            .and_then(|db| db.load_profile().ok())
            .and_then(|profile| profile.active_uid);
        let mut state = bridge.sync.borrow_mut();
        if !state.running {
            return InventoryMessageResponse { message: None };
        }
        state.generation = state.generation.saturating_add(1);
        state.running = false;
        let notice = Notice::info("已取消材料同步，本次结果不会写入。");
        if let Some(uid) = active_uid {
            state.message = Some((uid, notice.clone()));
        }
        InventoryMessageResponse {
            message: Some(notice.snapshot()),
        }
    }
}

fn profile_uids_contains(uids: &[String], uid: &str) -> bool {
    uids.iter().any(|candidate| candidate == uid)
}

#[cfg(all(test, target_os = "windows"))]
#[expect(
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "bridge projection and persistence tests fail fast with their context"
)]
mod tests {
    use std::collections::BTreeMap;

    use artifact_engine::{
        ArtifactId, EnhanceCandidate, EnhancePrediction, EnhanceTargetSummary, TriageCategory,
        TriageReport, TriageResult, TriageRule, TriageRuleKind, TriageSummary,
        builds::filters::{FilterPlan, SetFilter, SlotFilter},
    };
    use genshin_go_core::encyclopedia::keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey};

    use super::*;
    use genshin_go_core::local_db::TempDb;
    use serde_json::{Value, json};

    fn to_value<T: nsh_core::element::JsValue>(value: &T) -> Value {
        nsh_core::element::to_json(value).expect("typed json")
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "test helper parses a JSON request mirror"
    )]
    fn browse_filters(value: Value) -> BrowseFilters {
        let request: InventoryBrowseRequest =
            nsh_core::element::from_json(&value).expect("browse request");
        BrowseFilters::from_request(&request)
    }

    fn row_json(row: &Row, position: usize) -> Value {
        to_value(&row_projection(row, position))
    }

    fn triage_row_json(
        position: usize,
        index: usize,
        artifact: &artifact_engine::Artifact,
        result: &artifact_engine::TriageResult,
        data: Option<&Data>,
        labels: &TriageLabels,
    ) -> Value {
        to_value(&triage_row_projection(
            position, index, artifact, result, data, labels,
        ))
    }

    fn filters_json(plan: &FilterPlan, labels: &TriageLabels, data: Option<&Data>) -> Value {
        to_value(&filters_projection(plan, labels, data))
    }

    fn build_analysis_projection(
        entry: &CachedAnalysis,
        resolved_index: usize,
        view: &str,
        filter: &str,
        page: usize,
        labels: &TriageLabels,
        data: Option<&Data>,
    ) -> Value {
        to_value(&super::build_analysis_projection(
            entry,
            resolved_index,
            view,
            filter,
            page,
            labels,
            data,
        ))
    }

    fn build_enhance_projection(
        entry: &CachedEnhancement,
        resolved_index: usize,
        request: &Value,
        labels: &TriageLabels,
        data: Option<&Data>,
    ) -> Value {
        let parsed: InventoryEnhanceRequest =
            nsh_core::element::from_json(request).expect("enhance request");
        to_value(&super::build_enhance_projection(
            entry,
            resolved_index,
            &parsed,
            labels,
            data,
        ))
    }

    fn diff_projection(diff: &SnapshotDiff, data: Option<&Data>) -> Value {
        to_value(&super::diff_projection(diff, data))
    }

    fn engine_artifact(index: usize) -> artifact_engine::Artifact {
        artifact_engine::Artifact {
            id: ArtifactId::new(format!("artifact-{index}")).expect("artifact id"),
            set_key: ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("set key"),
            slot: SlotKey::Flower,
            rarity: 5,
            level: 0,
            main_stat: StatKey::Hp,
            substats: Vec::new(),
            unactivated_substats: Vec::new(),
            location: None,
            locked: false,
        }
    }

    fn cached_fixture(count: usize) -> CachedAnalysis {
        let artifacts = (0..count).map(engine_artifact).collect::<Vec<_>>();
        let mut results = Vec::with_capacity(count);
        let mut summary = TriageSummary::default();
        for index in 0..count {
            let category = match index % 3 {
                0 => TriageCategory::Keep,
                1 => TriageCategory::Material,
                _ => TriageCategory::SuggestLock,
            };
            summary.total += 1;
            match category {
                TriageCategory::Keep => summary.keep += 1,
                TriageCategory::SuggestLock => summary.suggest_lock += 1,
                TriageCategory::SuggestUnlock => summary.suggest_unlock += 1,
                TriageCategory::Material => summary.material += 1,
                TriageCategory::Protected => summary.protected += 1,
            }
            results.push(TriageResult {
                artifact_id: ArtifactId::new(format!("artifact-{index}")).expect("artifact id"),
                category,
                target_id: Some("default:HuTao:main-dps".into()),
                character_key: Some(CharacterKey::from_key("HuTao").expect("character key")),
                purpose: Some("main-dps".into()),
                score: Some(artifact_engine::TriageScore {
                    normalized_score: 62.5,
                    weighted_rolls: 4.2,
                    main_stat_match: 1.0,
                }),
                rules: vec![TriageRule {
                    kind: TriageRuleKind::LockState,
                    text: "加锁状态：当前未锁定，建议加锁".into(),
                }],
            });
        }
        let report = TriageReport { results, summary };
        let filters = FilterPlan {
            sets: vec![SetFilter {
                set_key: Some(ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("set key")),
                slots: vec![SlotFilter {
                    slot: SlotKey::Flower,
                    main_stats: vec![StatKey::Hp],
                    key_substats: vec![StatKey::CritRate, StatKey::CritDamage],
                    targets: Vec::new(),
                }],
                targets: Vec::new(),
            }],
            target_count: 13,
            clause_count: 5,
        };
        let bytes = analysis::estimate_bytes(&artifacts, &report, &filters);
        CachedAnalysis {
            uid: "123456789".into(),
            snapshot_id: 7,
            settings: TriageSettings::default(),
            artifacts,
            report,
            filters,
            estimated_bytes: bytes,
        }
    }

    #[test]
    fn triage_projection_pages_thirty_rows_and_filters_categories() {
        let entry = cached_fixture(45);
        let labels = TriageLabels::default();
        let first = build_analysis_projection(&entry, 0, "triage", "all", 0, &labels, None);
        assert_eq!(first["available"], true);
        assert_eq!(first["selectedIndex"], 0);
        let triage = &first["triage"];
        assert_eq!(triage["total"], 45);
        assert_eq!(triage["page"], 0);
        assert_eq!(triage["pageCount"], 2);
        assert_eq!(triage["pageSize"], 30);
        let rows = triage["rows"].as_array().expect("rows");
        assert_eq!(rows.len(), 30);
        assert_eq!(rows[0]["categoryLabel"], "保留");
        assert_eq!(rows[1]["categoryLabel"], "可作素材");
        assert_eq!(rows[2]["categoryLabel"], "建议加锁");
        assert_eq!(
            rows[0]["rules"][0]["text"],
            "加锁状态：当前未锁定，建议加锁"
        );
        assert_eq!(rows[0]["targetLabel"], "胡桃·主C");

        let second = build_analysis_projection(&entry, 0, "triage", "all", 1, &labels, None);
        assert_eq!(second["triage"]["page"], 1);
        assert_eq!(second["triage"]["rows"].as_array().expect("rows").len(), 15);

        let filtered = build_analysis_projection(&entry, 0, "triage", "material", 0, &labels, None);
        assert_eq!(filtered["triage"]["total"], 15);
        assert_eq!(filtered["triage"]["pageCount"], 1);
        assert_eq!(
            filtered["triage"]["rows"].as_array().expect("rows").len(),
            15
        );
        assert!(
            filtered["triage"]["rows"]
                .as_array()
                .expect("rows")
                .iter()
                .all(|row| row["categoryLabel"] == "可作素材")
        );

        let summary = first["summary"].as_array().expect("summary");
        assert_eq!(summary.len(), 6);
        assert_eq!(summary[0]["key"], "all");
        assert_eq!(summary[0]["count"], 45);
    }

    #[test]
    fn triage_projection_returns_merged_filter_rules_for_filter_view() {
        let entry = cached_fixture(3);
        let labels = TriageLabels::default();
        let value = build_analysis_projection(&entry, 2, "filters", "all", 0, &labels, None);
        assert_eq!(value["selectedIndex"], 2);
        assert!(value["triage"].is_null());
        let filters = &value["filters"];
        assert_eq!(filters["targetCount"], 13);
        assert_eq!(filters["clauseCount"], 5);
        let set = &filters["sets"][0];
        assert_eq!(set["setLabel"], "炽烈的炎之魔女");
        let slot = &set["slots"][0];
        assert_eq!(slot["slotLabel"], "生之花");
        assert_eq!(slot["mainText"], "主词条：生命值");
        assert_eq!(slot["substatText"], "关键副词条：暴击率、暴击伤害");
    }

    #[test]
    fn triage_settings_update_validates_bounds_and_persists_across_reopen()
    -> Result<(), Box<dyn std::error::Error>> {
        let current = TriageSettings::default();
        let update: InventoryTriageSettingsUpdate = nsh_core::element::from_json(&json!({
            "protectFourStar": false,
            "protectHighLevel": true,
            "highLevelMin": 20,
            "protectEquipped": false,
        }))
        .expect("settings update");
        let parsed = parse_triage_settings_update(current, &update)?;
        assert!(!parsed.protect_four_star);
        assert_eq!(parsed.high_level_min, 20);
        assert!(!parsed.protect_equipped);
        assert!(
            parse_triage_settings_update(
                current,
                &InventoryTriageSettingsUpdate {
                    high_level_min: Some(21),
                    ..InventoryTriageSettingsUpdate::default()
                }
            )
            .is_err()
        );
        assert!(
            nsh_core::element::from_json::<InventoryTriageSettingsUpdate>(
                &json!({ "protectEquipped": "yes" })
            )
            .is_err()
        );
        assert!(
            nsh_core::element::from_json::<InventoryTriageSettingsUpdate>(
                &json!({ "highLevelMin": -1 })
            )
            .is_err()
        );

        let temp = TempDb::with_uids("genshin-go-bridge-triage-settings", &["123456789"])?;
        assert_eq!(
            genshin_go_core::artifact::load_triage_settings(&temp, "123456789")?,
            TriageSettings::default()
        );
        genshin_go_core::artifact::save_triage_settings(&temp, "123456789", &parsed)?;
        let reopened = LocalDb::open(temp.app_data().clone())?;
        assert_eq!(
            genshin_go_core::artifact::load_triage_settings(&reopened, "123456789")?,
            parsed
        );
        assert!(
            genshin_go_core::artifact::save_triage_settings(
                &reopened,
                "123456789",
                &TriageSettings {
                    high_level_min: 21,
                    ..TriageSettings::default()
                }
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn enhance_projection_pages_filters_sorts_and_excludes() {
        let hu_tao = CharacterKey::from_key("HuTao").expect("char");
        let xiangling = CharacterKey::from_key("Xiangling").expect("char");
        let labels = TriageLabels::default()
            .with_character(hu_tao.clone(), "胡桃")
            .with_character(xiangling.clone(), "香菱");
        let target_a = EnhanceTargetSummary {
            target_id: "hu-tao-main".into(),
            character_key: hu_tao.clone(),
            purpose: "main-dps".into(),
            priority: 10,
            baseline_available: true,
            baseline_score: Some(80.0),
        };
        let target_b = EnhanceTargetSummary {
            target_id: "xiangling-sub".into(),
            character_key: xiangling.clone(),
            purpose: "sub-dps".into(),
            priority: 20,
            baseline_available: false,
            baseline_score: None,
        };
        let mut artifacts = Vec::new();
        let mut candidates = Vec::new();
        for index in 0..45_usize {
            let id = format!("enhance-{index}");
            let mut artifact = engine_artifact(index);
            artifact.id = ArtifactId::new(id.clone()).expect("id");
            artifact.level = 0;
            artifact.substats = vec![
                artifact_engine::ArtifactSubstat {
                    key: StatKey::CritRate,
                    value: 3.11,
                    initial_value: Some(3.11),
                    rolls: vec![3.11],
                },
                artifact_engine::ArtifactSubstat {
                    key: StatKey::CritDamage,
                    value: 6.22,
                    initial_value: Some(6.22),
                    rolls: vec![6.22],
                },
                artifact_engine::ArtifactSubstat {
                    key: StatKey::HpPercent,
                    value: 4.66,
                    initial_value: Some(4.66),
                    rolls: vec![4.66],
                },
            ];
            artifact.unactivated_substats = vec![artifact_engine::ArtifactSubstat {
                key: StatKey::ElementalMastery,
                value: 16.32,
                initial_value: None,
                rolls: Vec::new(),
            }];
            let mut predictions = vec![EnhancePrediction {
                target_id: target_a.target_id.clone(),
                character_key: hu_tao.clone(),
                purpose: "main-dps".into(),
                baseline_available: true,
                baseline_score: Some(80.0),
                improvement_probability: Some(
                    0.5 - f64::from(u32::try_from(index).unwrap_or(0)) * 0.001,
                ),
                expected_positive_gain: Some(
                    2.0 - f64::from(u32::try_from(index).unwrap_or(0)) * 0.02,
                ),
                starter_probability: None,
                starter_threshold: 60.0,
                threshold_slot_score: 70.0,
                max_gain: 3.0,
                next_checkpoint: 4,
                distribution_states: 16,
                bounds: None,
            }];
            if index % 2 == 0 {
                predictions.push(EnhancePrediction {
                    target_id: target_b.target_id.clone(),
                    character_key: xiangling.clone(),
                    purpose: "sub-dps".into(),
                    baseline_available: false,
                    baseline_score: None,
                    improvement_probability: None,
                    expected_positive_gain: None,
                    starter_probability: Some(
                        0.4 + f64::from(u32::try_from(index).unwrap_or(0)) * 0.002,
                    ),
                    starter_threshold: 60.0,
                    threshold_slot_score: 60.0,
                    max_gain: 2.0,
                    next_checkpoint: 4,
                    distribution_states: 16,
                    bounds: None,
                });
            }
            let primary = predictions[0].clone();
            candidates.push(EnhanceCandidate {
                artifact_id: artifact.id.clone(),
                set_key: artifact.set_key.clone(),
                slot: artifact.slot,
                rarity: artifact.rarity,
                level: 0,
                main_stat: artifact.main_stat,
                max_level: 20,
                next_checkpoint: 4,
                exact_rolls: true,
                missing_rolls: false,
                predictions,
                primary_target_id: primary.target_id,
                primary_expected_gain: 2.0,
                primary_probability: 0.5,
                primary_starter: false,
            });
            artifacts.push(artifact);
        }
        let analysis = artifact_engine::EnhanceAnalysis {
            cancelled: false,
            targets: vec![target_a, target_b],
            candidates,
            excluded_count: 0,
            total_candidates: 45,
        };
        let bytes = analysis::estimate_enhance_bytes(&artifacts, &analysis);
        assert!(bytes > 0 && bytes < 12 * 1024 * 1024);
        let entry = CachedEnhancement {
            uid: "123456789".into(),
            snapshot_id: 7,
            artifacts,
            analysis,
            estimated_bytes: bytes,
        };
        let first = build_enhance_projection(
            &entry,
            0,
            &json!({ "page": 0, "sort": "expectedGain", "targetId": "all", "excludedIds": [] }),
            &labels,
            None,
        );
        assert_eq!(first["available"], true);
        assert_eq!(first["total"], 45);
        assert_eq!(first["page"], 0);
        assert_eq!(first["pageCount"], 2);
        assert_eq!(first["pageSize"], 30);
        assert_eq!(first["rows"].as_array().expect("rows").len(), 30);
        assert_eq!(first["rows"][0]["cardTestId"], "inventory-enhance-card-0");
        assert_eq!(first["rows"][0]["targetLabel"], "胡桃·主C");
        assert_eq!(first["rows"][0]["nextCheckpoint"], 4);
        assert_eq!(
            first["rows"][0]["artifact"]["substats"]
                .as_array()
                .expect("subs")
                .len(),
            3
        );
        assert_eq!(
            first["rows"][0]["artifact"]["unactivated"][0]["text"],
            "待激活 元素精通 16.32"
        );
        assert_eq!(first["targets"].as_array().expect("targets").len(), 2);
        assert_eq!(first["targets"][1]["count"], 23);

        let second = build_enhance_projection(
            &entry,
            0,
            &json!({ "page": 1, "sort": "expectedGain" }),
            &labels,
            None,
        );
        assert_eq!(second["page"], 1);
        assert_eq!(second["rows"].as_array().expect("rows").len(), 15);

        let filtered = build_enhance_projection(
            &entry,
            0,
            &json!({ "page": 0, "sort": "probability", "targetId": "xiangling-sub" }),
            &labels,
            None,
        );
        assert_eq!(filtered["total"], 23);
        assert_eq!(filtered["targetId"], "xiangling-sub");
        let filtered_rows = filtered["rows"].as_array().expect("rows");
        assert!(
            filtered_rows
                .iter()
                .all(|row| row["targetLabel"] == "香菱·副C")
        );
        assert_eq!(filtered_rows[0]["starter"], true);
        assert_eq!(filtered_rows[0]["improvementProbability"], Value::Null);
        assert!(filtered_rows[0]["starterProbability"].as_f64().is_some());

        let excluded = build_enhance_projection(
            &entry,
            0,
            &json!({
                "page": 0,
                "sort": "expectedGain",
                "excludedIds": ["enhance-0", "enhance-1", "enhance-44"],
            }),
            &labels,
            None,
        );
        assert_eq!(excluded["excludedCount"], 3);
        assert_eq!(excluded["total"], 42);
        assert_eq!(excluded["rows"][0]["artifactId"], "enhance-2");
        let restored = build_enhance_projection(
            &entry,
            0,
            &json!({ "page": 0, "sort": "expectedGain", "excludedIds": [] }),
            &labels,
            None,
        );
        assert_eq!(restored["excludedCount"], 0);
        assert_eq!(restored["total"], 45);
    }

    #[test]
    fn export_helper_writes_standard_snapshot_for_latest_uid()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-bridge-export", &["123456789"])?;
        let destination = temp.app_data().root().join("exported.json");
        assert!(super::super::export_latest_snapshot(&temp, "123456789", &destination).is_err());

        let mut inventory = Inventory {
            weapons: vec![Weapon {
                key: "StaffOfHoma".into(),
                level: 90,
                ascension: 6,
                refinement: 1,
                location: None,
                lock: Some(true),
                extra: BTreeMap::new(),
            }],
            artifacts: vec![Artifact {
                set_key: "CrimsonWitchOfFlames".into(),
                slot_key: "flower".into(),
                rarity: 5,
                main_stat_key: "hp".into(),
                level: 20,
                substats: vec![super::super::archive::Substat {
                    key: "critRate_".into(),
                    value: 15.6,
                    initial_value: Some(3.9),
                    rolls: vec![3.9, 3.9, 3.9, 3.9],
                    extra: BTreeMap::new(),
                }],
                unactivated_substats: vec![super::super::archive::Substat {
                    key: "eleMas".into(),
                    value: 16.32,
                    initial_value: None,
                    rolls: Vec::new(),
                    extra: BTreeMap::new(),
                }],
                location: None,
                lock: Some(false),
                extra: BTreeMap::new(),
            }],
            materials: BTreeMap::from([("Mora".into(), 500)]),
        };
        super::super::save_captured_inventory(&temp, "123456789", &inventory, 1_760_000_000_000)?;
        let exported = super::super::export_latest_snapshot(&temp, "123456789", &destination)?;
        assert_eq!(exported.weapons, 1);
        assert_eq!(exported.artifacts, 1);
        assert_eq!(exported.materials, 1);
        let archive = super::super::archive::Archive::read(&destination)?;
        assert_eq!(archive.uid.as_deref(), Some("123456789"));
        assert_eq!(archive.coverage, ALL);
        assert_eq!(archive.inventory.artifacts[0].substats[0].rolls.len(), 4);
        assert_eq!(archive.inventory.artifacts[0].unactivated_substats.len(), 1);
        inventory.materials.clear();
        assert_ne!(archive.inventory.weapons.len(), inventory.materials.len());
        Ok(())
    }

    fn data_pack() -> Data {
        Data::parse(include_bytes!("../../../../assets/encyclopedia-v3.json"))
            .expect("encyclopedia data")
    }

    fn sample_inventory() -> Inventory {
        Inventory {
            weapons: vec![Weapon {
                key: "StaffOfHoma".into(),
                level: 90,
                ascension: 6,
                refinement: 1,
                location: Some("HuTao".into()),
                lock: Some(true),
                extra: BTreeMap::new(),
            }],
            artifacts: vec![Artifact {
                set_key: "CrimsonWitchOfFlames".into(),
                slot_key: "flower".into(),
                rarity: 5,
                main_stat_key: "hp".into(),
                level: 8,
                substats: vec![super::super::archive::Substat {
                    key: "critRate_".into(),
                    value: 11.7,
                    initial_value: Some(3.9),
                    rolls: vec![3.9, 3.9, 3.9],
                    extra: BTreeMap::new(),
                }],
                unactivated_substats: Vec::new(),
                location: Some("HuTao".into()),
                lock: Some(false),
                extra: BTreeMap::new(),
            }],
            materials: BTreeMap::from([("Mora".into(), 100), ("HerosWit".into(), 20)]),
        }
    }

    #[test]
    fn browse_rows_project_owners_structured_columns_and_multidimensional_filters() {
        let data = data_pack();
        let inventory = sample_inventory();
        let rows = collect_rows(&inventory, DisplayCategory::Artifacts, Some(&data));
        assert_eq!(rows.len(), 1);
        let row = rows.first().expect("artifact row");
        let value = row_json(row, 0);
        assert_eq!(value["setKey"], "CrimsonWitchOfFlames");
        assert_eq!(value["ownerKey"], "HuTao");
        assert_eq!(value["ownerName"], "胡桃");
        assert_eq!(value["equipped"], true);
        assert_eq!(value["slotKey"], "flower");
        assert_eq!(value["slotLabel"], "生之花");
        assert_eq!(value["mainStatText"], "生命值");
        assert_eq!(value["locked"], false);
        assert_eq!(value["ownerIcon"]["category"], "characters");
        assert_eq!(value["ownerIcon"]["key"], "HuTao");

        let filters = browse_filters(json!({
            "rarity": 5,
            "slot": "flower",
            "set": "CrimsonWitchOfFlames",
            "locked": "unlocked",
            "equipped": "equipped",
        }));
        assert!(filters.matches(row));
        let excluded = browse_filters(json!({
            "rarity": 5,
            "slot": "flower",
            "set": "CrimsonWitchOfFlames",
            "locked": "locked",
            "equipped": "equipped",
        }));
        assert!(!excluded.matches(row));
        let wrong_slot = browse_filters(json!({ "slot": "plume" }));
        assert!(!wrong_slot.matches(row));
        let wrong_rarity = browse_filters(json!({ "rarity": 4 }));
        assert!(!wrong_rarity.matches(row));

        let options = to_value(&artifact_set_options(&rows, Some(&data)));
        assert_eq!(options.as_array().expect("options").len(), 1);
        assert_eq!(options[0]["key"], "CrimsonWitchOfFlames");
        assert_eq!(options[0]["count"], 1);
        assert_eq!(options[0]["icon"]["category"], "artifact-sets");
        assert_eq!(options[0]["icon"]["slot"], "flower");
        assert_eq!(options[0]["label"], "炽烈的炎之魔女");

        let weapon_rows = collect_rows(&inventory, DisplayCategory::Weapons, Some(&data));
        let weapon = row_json(&weapon_rows[0], 0);
        assert_eq!(weapon["ownerKey"], "HuTao");
        assert_eq!(weapon["equipped"], true);
        assert_eq!(weapon["locked"], true);
        let weapon_filter = browse_filters(json!({ "locked": "locked" }));
        assert!(weapon_filter.matches(&weapon_rows[0]));
        let polearm_filter = browse_filters(json!({ "weaponType": "长柄武器" }));
        assert!(polearm_filter.is_active());
        assert!(polearm_filter.matches(&weapon_rows[0]));
        let claymore_filter = browse_filters(json!({ "weaponType": "双手剑" }));
        assert!(claymore_filter.is_active());
        assert!(!claymore_filter.matches(&weapon_rows[0]));
        assert!(!browse_filters(json!({ "weaponType": "all" })).is_active());
        let character =
            item_icon::resolve_item_entry(&data, EncyclopediaCategory::Characters, "HuTao")
                .expect("character entry");
        assert!(item_icon::character_icon_url(&data, character, None).is_some());
    }

    #[test]
    fn diff_projection_lists_mora_materials_weapons_and_artifact_upgrades()
    -> Result<(), Box<dyn std::error::Error>> {
        let data = data_pack();
        let temp = TempDb::with_uids("genshin-go-bridge-diff", &["123456789"])?;
        let mut base = sample_inventory();
        base.artifacts[0].level = 0;
        base.artifacts[0].substats = vec![super::super::archive::Substat {
            key: "critRate_".into(),
            value: 3.9,
            initial_value: Some(3.9),
            rolls: vec![3.9],
            extra: BTreeMap::new(),
        }];
        super::super::save_captured_inventory(&temp, "123456789", &base, 1_759_900_000_000)?;
        let mut target = sample_inventory();
        target.weapons.push(Weapon {
            key: "AmosBow".into(),
            level: 70,
            ascension: 4,
            refinement: 1,
            location: Some("HuTao".into()),
            lock: Some(false),
            extra: BTreeMap::new(),
        });
        target.materials = BTreeMap::from([
            ("Mora".into(), 650),
            ("HerosWit".into(), 20),
            ("Primogem".into(), 40),
        ]);
        super::super::save_captured_inventory(&temp, "123456789", &target, 1_760_000_000_000)?;
        let history = super::super::store::list(&temp, "123456789")?;
        let target_id = history.first().ok_or("target header")?.id;
        let base_id = history.get(1).ok_or("base header")?.id;
        let diff = super::super::diff_snapshots(&temp, "123456789", base_id, target_id)?;
        let value = diff_projection(&diff, Some(&data));
        assert_eq!(value["comparable"]["materials"], true);
        assert_eq!(value["comparable"]["weapons"], true);
        assert_eq!(value["comparable"]["artifacts"], true);
        assert_eq!(value["mora"]["name"], "摩拉");
        assert_eq!(value["mora"]["base"], 100);
        assert_eq!(value["mora"]["target"], 650);
        assert_eq!(value["mora"]["delta"], 550);
        let materials = value["materials"].as_array().expect("materials");
        assert_eq!(materials.len(), 1);
        assert_eq!(materials[0]["name"], "原石");
        assert_eq!(materials[0]["delta"], 40);
        let weapons = value["newWeapons"].as_array().expect("weapons");
        assert!(weapons.iter().any(|weapon| weapon["name"] == "阿莫斯之弓"));
        assert!(weapons.iter().any(|weapon| weapon["ownerName"] == "胡桃"));
        let upgrades = value["upgradedArtifacts"].as_array().expect("upgrades");
        assert_eq!(upgrades.len(), 1);
        assert_eq!(upgrades[0]["transitionKind"], "upgrade");
        assert_eq!(upgrades[0]["oldLevel"], 0);
        assert_eq!(upgrades[0]["newLevel"], 8);
        assert_eq!(upgrades[0]["ownerName"], "胡桃");
        assert_eq!(
            upgrades[0]["artifact"]["substats"]
                .as_array()
                .expect("substats")
                .len(),
            1
        );

        Ok(())
    }

    #[test]
    fn triage_row_exposes_artifact_substats_owner_and_filter_icons()
    -> Result<(), Box<dyn std::error::Error>> {
        let data = data_pack();
        let labels = triage_labels(Some(&data));
        let result = TriageResult {
            artifact_id: ArtifactId::new("artifact-0").expect("id"),
            category: TriageCategory::Keep,
            target_id: Some("default:HuTao:main-dps".into()),
            character_key: Some(CharacterKey::from_key("HuTao").expect("character")),
            purpose: Some("main-dps".into()),
            score: Some(artifact_engine::TriageScore {
                normalized_score: 70.0,
                weighted_rolls: 4.5,
                main_stat_match: 1.0,
            }),
            rules: vec![TriageRule {
                kind: TriageRuleKind::LockState,
                text: "加锁状态：当前已锁定".into(),
            }],
        };
        let mut artifact = engine_artifact(0);
        artifact.level = 8;
        artifact.location = Some(CharacterKey::from_key("HuTao").expect("character"));
        artifact.substats = vec![
            artifact_engine::ArtifactSubstat {
                key: StatKey::CritRate,
                value: 11.7,
                initial_value: Some(3.9),
                rolls: vec![3.9, 3.9, 3.9],
            },
            artifact_engine::ArtifactSubstat {
                key: StatKey::CritDamage,
                value: 7.0,
                initial_value: Some(7.0),
                rolls: vec![7.0],
            },
        ];
        let row = triage_row_json(0, 0, &artifact, &result, Some(&data), &labels);
        assert_eq!(row["ownerKey"], "HuTao");
        assert_eq!(row["ownerName"], "胡桃");
        assert_eq!(row["equipped"], true);
        assert_eq!(row["slotKey"], "flower");
        assert_eq!(row["locked"], false);
        assert_eq!(
            row["artifact"]["substats"]
                .as_array()
                .expect("substats")
                .len(),
            2
        );
        assert_eq!(
            row["artifact"]["substats"][0]["text"],
            "暴击率 11.7% · 成长 3 次"
        );
        assert_eq!(row["ownerIcon"]["category"], "characters");

        let plan = FilterPlan {
            sets: vec![SetFilter {
                set_key: Some(ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("set")),
                slots: vec![SlotFilter {
                    slot: SlotKey::Flower,
                    main_stats: vec![StatKey::Hp],
                    key_substats: vec![StatKey::CritRate],
                    targets: vec![artifact_engine::builds::filters::FilterTarget {
                        target_id: "default:HuTao:main-dps".into(),
                        character_key: CharacterKey::from_key("HuTao").expect("character"),
                        purpose: "main-dps".into(),
                        priority: 10,
                    }],
                }],
                targets: vec![],
            }],
            target_count: 1,
            clause_count: 1,
        };
        let filter_json = filters_json(&plan, &labels, Some(&data));
        assert_eq!(
            filter_json["sets"][0]["setIcon"]["category"],
            "artifact-sets"
        );
        assert_eq!(filter_json["sets"][0]["setIcon"]["slot"], "flower");
        assert_eq!(
            filter_json["sets"][0]["slots"][0]["slotIcon"]["slot"],
            "flower"
        );
        assert_eq!(
            filter_json["sets"][0]["slots"][0]["targets"][0]["characterName"],
            "胡桃"
        );
        assert_eq!(
            filter_json["sets"][0]["slots"][0]["targets"][0]["icon"]["category"],
            "characters"
        );

        let temp = TempDb::with_uids("genshin-go-bridge-reset-triage", &["123456789"])?;
        let custom = TriageSettings {
            protect_four_star: false,
            protect_high_level: true,
            high_level_min: 20,
            protect_equipped: false,
        };
        genshin_go_core::artifact::save_triage_settings(&temp, "123456789", &custom)?;
        assert_eq!(
            reset_triage_settings_for(&temp, "123456789")?,
            TriageSettings::default()
        );
        assert_eq!(
            genshin_go_core::artifact::load_triage_settings(&temp, "123456789")?,
            TriageSettings::default()
        );
        Ok(())
    }
}
