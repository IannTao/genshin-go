//! Typed profile bridge contracts (C4 / #340).
//!
//! Rust `#[derive(JsObject)]` types are the single source of truth for the
//! `NativeProfile` snapshot, preset actions and detail projections. JSON
//! projections in `profile_bridge.rs` convert through `from_json` at the
//! bridge boundary, so the generated TSX declarations carry the exact shape.

use crate::error_text::NoticeSnapshot;
use crate::planner::contracts::PlannerSnapshot;
use nsh_core::element::from_json;
use nsh_core::prelude::*;
use serde_json::Value;

/// One profile roster/detail icon reference.
#[derive(Clone, Debug, PartialEq, JsObject)]
#[prop(tag = "kind")]
pub(crate) enum ProfileIconRef {
    /// Character portrait icon.
    Character {
        key: String,
        config_id: Option<String>,
        rarity: Option<u32>,
    },
    /// Gacha splash art icon.
    Gacha {
        key: String,
        config_id: Option<String>,
        rarity: Option<u32>,
    },
    /// Equipped weapon icon.
    Weapon { key: String, rarity: Option<u32> },
    /// Artifact set slot icon.
    Artifact {
        set_key: String,
        slot: String,
        rarity: Option<u32>,
    },
    /// Material or item icon.
    Item { key: String, rarity: Option<u32> },
    /// Combat talent icon.
    Skill {
        key: String,
        config_id: Option<String>,
        element: Option<String>,
        slot: Option<String>,
        rarity: Option<u32>,
    },
    /// Passive talent icon.
    Passive {
        key: String,
        config_id: Option<String>,
        element: Option<String>,
        index: Option<String>,
        rarity: Option<u32>,
    },
    /// Constellation icon.
    Constellation {
        key: String,
        config_id: Option<String>,
        element: Option<String>,
        index: Option<String>,
        rarity: Option<u32>,
    },
}

/// Request for opening a preset editor.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetCreateRequest {
    /// Explicit character identity; defaults to the selected character.
    pub identity: Option<String>,
}

/// Request carrying one saved preset id.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetIdRequest {
    /// Saved preset id.
    pub preset_id: i64,
}

/// Request updating the preset editor name draft.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetNameRequest {
    /// Draft preset name.
    pub name: String,
}

/// Request carrying one editor slot key.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetSlotRequest {
    /// Slot key such as `flower`.
    pub slot: String,
}

/// Request changing the picker set filter.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetPickerFilterRequest {
    /// Set key filter; null shows every set.
    pub set_key: Option<String>,
}

/// Request selecting one warehouse artifact row.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetPickerSelectRequest {
    /// Zero-based artifact row index.
    pub index: usize,
}

/// Request changing the wear target character.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetWearTargetRequest {
    /// Saved preset id.
    pub preset_id: i64,
    /// Target roster character identity.
    pub target_guid: String,
}

/// Request performing the read-only wear preview.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetWearPreviewRequest {
    /// Saved preset id.
    pub preset_id: i64,
    /// Target roster character identity.
    pub target_guid: String,
}

/// Request adding a manually entered scene id.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetSceneAddRequest {
    /// Saved preset id.
    pub preset_id: i64,
    /// Manually entered scene id.
    pub raw: String,
}

/// Request removing one scene condition id.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetSceneRemoveRequest {
    /// Saved preset id.
    pub preset_id: i64,
    /// Scene id to remove.
    pub scene_id: String,
}

/// Request toggling one teammate condition.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetTeamToggleRequest {
    /// Saved preset id.
    pub preset_id: i64,
    /// Roster character identity to toggle.
    pub member_guid: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ProfileStatus {
    pub known: bool,
    pub source: String,
    pub display: Option<String>,
    pub relative: Option<String>,
    pub stale: bool,
    pub stale_label: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct RosterWeapon {
    pub key: String,
    pub name: String,
    pub level: f64,
    pub refinement: f64,
    pub ascension: f64,
    pub rarity: f64,
    pub icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct RosterArtifactSet {
    pub set_key: String,
    pub name: String,
    pub slot: String,
    pub rarity: f64,
    pub icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct RosterCard {
    pub identity: String,
    pub key: String,
    pub element_key: String,
    pub element_label: String,
    pub test_id_open: String,
    pub test_id_icon: String,
    pub name: String,
    pub element_badge: Option<String>,
    pub level: f64,
    pub ascension: f64,
    pub constellation: f64,
    pub constellation_label: String,
    pub rarity: Option<f64>,
    pub weapon_type_key: Option<String>,
    pub weapon_type_label: String,
    pub level_line: String,
    pub talent_line: String,
    pub talents: Vec<f64>,
    pub growth_key: Option<String>,
    pub weapon: Option<RosterWeapon>,
    pub artifact_set: Option<RosterArtifactSet>,
    pub icon: Option<ProfileIconRef>,
    pub gacha_icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ProfileProxyState {
    pub writable: bool,
    pub label: String,
    pub detail: String,
    pub read_only_hint: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct RosterSnapshot {
    pub state: String,
    pub error: Option<String>,
    pub status: Option<ProfileStatus>,
    pub cards: Vec<RosterCard>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ProfileRoleData {
    pub roster: f64,
    pub growth: f64,
    pub inventory: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ArtifactSubstatRow {
    pub key: String,
    pub label: String,
    pub value: String,
    pub raw: f64,
    pub rolls: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ArtifactSlotRow {
    pub slot_key: String,
    pub slot_label: String,
    pub test_id: String,
    pub content: String,
    pub has_artifact: bool,
    pub set_key: Option<String>,
    pub set_name: Option<String>,
    pub rarity: Option<f64>,
    pub level: Option<f64>,
    pub main_stat_key: Option<String>,
    pub main_stat_label: Option<String>,
    pub main_stat_value: Option<String>,
    pub substats: Option<Vec<ArtifactSubstatRow>>,
    pub substats_text: Option<String>,
    pub icon: Option<ProfileIconRef>,
    pub icon_test_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ArtifactSetEffect {
    pub set_key: String,
    pub set_name: String,
    pub count: f64,
    pub rarity: f64,
    pub icon: Option<ProfileIconRef>,
    pub effects: Vec<ArtifactSetEffectEffects>,
    pub two_piece: String,
    pub four_piece: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ArtifactSetEffectEffects {
    pub pieces: f64,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct RefreshedArtifact {
    pub slot_key: String,
    pub test_id: String,
    pub content: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ArtifactsSnapshot {
    pub error: Option<String>,
    pub has_snapshot: bool,
    pub captured_text: Option<String>,
    pub stale: bool,
    pub stale_label: Option<String>,
    pub empty_text: String,
    pub count: f64,
    pub slots: Vec<ArtifactSlotRow>,
    pub set_effects: Vec<ArtifactSetEffect>,
    pub refreshed: Option<ArtifactsSnapshotRefreshed>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ArtifactsSnapshotRefreshed {
    pub title: String,
    pub slots: Vec<RefreshedArtifact>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetResultSlot {
    pub slot_key: String,
    pub test_id: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetResult {
    pub line: String,
    pub outcome_key: String,
    pub test_id: String,
    pub slots: Vec<PresetResultSlot>,
    pub affected: Option<PresetResultAffected>,
    pub conflicts: Option<PresetResultConflicts>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetResultAffected {
    pub test_id: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetResultConflicts {
    pub test_id: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetTarget {
    pub identity: String,
    pub test_id: String,
    pub label: String,
    pub selected: bool,
    pub icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetWearPreviewSlot {
    pub slot_key: String,
    pub label: String,
    pub ready: bool,
    pub detail: String,
    pub binding: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetWearPreview {
    pub ok: bool,
    pub error: Option<String>,
    pub preset_id: Option<f64>,
    pub preset_name: Option<String>,
    pub target_guid: Option<String>,
    pub target_name: Option<String>,
    pub lines: Option<Vec<String>>,
    pub slots: Option<Vec<PresetWearPreviewSlot>>,
    pub affected: Option<Vec<String>>,
    pub affected_line: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetWearPicker {
    pub test_id: String,
    pub title_test_id: String,
    pub title: String,
    pub targets: Vec<PresetTarget>,
    pub valid: bool,
    pub invalid_test_id: String,
    pub invalid_text: String,
    pub confirm_test_id: String,
    pub confirm_label: String,
    pub cancel_test_id: String,
    pub cancel_label: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct SceneChip {
    pub scene_id: String,
    pub label: String,
    pub test_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct TeamCandidate {
    pub identity: String,
    pub selected: bool,
    pub label: String,
    pub test_id: String,
    pub icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct AutomationPanel {
    pub test_id: String,
    pub scene: AutomationPanelScene,
    pub team: AutomationPanelTeam,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct AutomationPanelScene {
    pub title: String,
    pub current_scene_id: Option<f64>,
    pub add_current_label: String,
    pub add_current_test_id: String,
    pub current_empty_text: String,
    pub current_empty_test_id: String,
    pub input_test_id: String,
    pub input_label: String,
    pub input_placeholder: String,
    pub add_label: String,
    pub add_test_id: String,
    pub chips: Vec<SceneChip>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct AutomationPanelTeam {
    pub title: String,
    pub description: String,
    pub candidates: Vec<TeamCandidate>,
    pub empty_text: String,
    pub has_members: bool,
    pub clear_label: String,
    pub clear_test_id: String,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "preset automation projection exposes independent enabled, toggle, global and config flags"
)]
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetAutomation {
    pub status_text: String,
    pub status_test_id: String,
    pub status_label: String,
    pub enabled: bool,
    pub enabled_label: String,
    pub toggle_test_id: String,
    pub toggle_disabled: bool,
    pub scenes_text: String,
    pub scenes_test_id: String,
    pub team_text: String,
    pub team_test_id: String,
    pub summary_text: String,
    pub summary_test_id: String,
    pub global_enabled: bool,
    pub global_hint: Option<String>,
    pub global_hint_test_id: String,
    pub config_label: String,
    pub config_test_id: String,
    pub config_open: bool,
    pub panel: Option<AutomationPanel>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetCardSlotIcon {
    pub slot_key: String,
    pub label: String,
    pub icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetSlotRow {
    pub slot_key: String,
    pub label: String,
    pub test_id: String,
    pub icon: Option<ProfileIconRef>,
    pub icon_test_id: String,
    pub set_key: Option<String>,
    pub set_name: String,
    pub level: Option<f64>,
    pub level_label: Option<String>,
    pub main_stat_key: Option<String>,
    pub main_stat_label: String,
    pub owner: String,
    pub status_key: String,
    pub status_label: String,
    pub status_tone: String,
    pub status_test_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetCard {
    pub index: f64,
    pub id: f64,
    pub test_id: String,
    pub name: String,
    pub name_test_id: String,
    pub character_identity: String,
    pub character_key: String,
    pub character_element_key: String,
    pub character_name: String,
    pub character_rarity: Option<f64>,
    pub character_icon: Option<ProfileIconRef>,
    pub set_summary: String,
    pub slot_rows: Vec<PresetSlotRow>,
    pub slots: String,
    pub slots_test_id: String,
    pub slot_icons: Vec<PresetCardSlotIcon>,
    pub automation: PresetAutomation,
    pub result: Option<PresetResult>,
    pub gate_enabled: bool,
    pub wear_test_id: String,
    pub wear_label: String,
    pub wear_disabled_test_id: String,
    pub wear_disabled_text: String,
    pub wear_picker: Option<PresetWearPicker>,
    pub can_edit: bool,
    pub edit_test_id: String,
    pub edit_label: String,
    pub delete_test_id: String,
    pub delete_label: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PickerFilter {
    pub set_key: Option<String>,
    pub label: String,
    pub active: bool,
    pub test_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PickerArtifact {
    pub index: f64,
    pub container_test_id: String,
    pub summary_test_id: String,
    pub summary: String,
    pub set_name: String,
    pub level: f64,
    pub level_label: String,
    pub main_stat_label: String,
    pub substats_label: String,
    pub rarity: f64,
    pub icon: Option<ProfileIconRef>,
    pub select_test_id: String,
    pub select_label: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetPicker {
    pub test_id: String,
    pub title_test_id: String,
    pub title: String,
    pub slot_key: String,
    pub filters: Vec<PickerFilter>,
    pub sort_test_id: String,
    pub sort_label: String,
    pub close_test_id: String,
    pub close_label: String,
    pub list_test_id: String,
    pub list_text: String,
    pub artifacts: Vec<PickerArtifact>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct EditorSlot {
    pub slot_key: String,
    pub label: String,
    pub test_id: String,
    pub active: bool,
    pub summary_test_id: String,
    pub summary: String,
    pub selected_test_id: String,
    pub selected: String,
    pub icon: Option<ProfileIconRef>,
    pub level: Option<f64>,
    pub warehouse_test_id: String,
    pub warehouse_label: String,
    pub current_test_id: String,
    pub current_label: String,
    pub clear_test_id: String,
    pub clear_label: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetEditor {
    pub title: String,
    pub character_name: String,
    pub character_icon: Option<ProfileIconRef>,
    pub active_slot_key: String,
    pub active_slot_label: String,
    pub name_label: String,
    pub name_placeholder: String,
    pub name_test_id: String,
    pub name: String,
    pub slots: Vec<EditorSlot>,
    pub save_test_id: String,
    pub save_label: String,
    pub cancel_test_id: String,
    pub cancel_label: String,
    pub picker: Option<PresetPicker>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ConfirmDelete {
    pub preset_id: f64,
    pub title: String,
    pub description: String,
    pub cancel_label: String,
    pub confirm_label: String,
    pub dialog_test_id: String,
    pub cancel_test_id: String,
    pub confirm_test_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetsSnapshot {
    pub writable: bool,
    pub warehouse_error: Option<NoticeSnapshot>,
    pub readonly_text: Option<String>,
    pub create_label: String,
    pub disabled_label: String,
    pub error: Option<NoticeSnapshot>,
    pub notice: Option<NoticeSnapshot>,
    pub empty: bool,
    pub empty_title: String,
    pub empty_description: String,
    pub cards: Vec<PresetCard>,
    pub editor: Option<PresetEditor>,
    pub confirm_delete: Option<ConfirmDelete>,
    pub list_error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct LibraryLink {
    pub category: String,
    pub slug: String,
    pub name: String,
    pub label: String,
    pub test_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DetailWeapon {
    pub equipped: bool,
    pub key: Option<String>,
    pub name: String,
    pub weapon_type_key: String,
    pub weapon_type_label: String,
    pub level: f64,
    pub refinement: f64,
    pub ascension: f64,
    pub base_attack: Option<String>,
    pub secondary_label: Option<String>,
    pub secondary_value: Option<String>,
    pub rarity: Option<f64>,
    pub icon: Option<ProfileIconRef>,
    pub test_id: String,
    pub icon_test_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DetailCombatTalent {
    pub slot: String,
    pub label: String,
    pub name: String,
    pub level: f64,
    pub test_id: String,
    pub icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DetailPassiveTalent {
    pub index: f64,
    pub name: String,
    pub test_id: String,
    pub icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DetailConstellation {
    pub level: f64,
    pub name: String,
    pub description: String,
    pub unlocked: bool,
    pub test_id: String,
    pub icon: Option<ProfileIconRef>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DetailStatRow {
    pub label: String,
    pub value: String,
    pub test_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DetailStats {
    pub summary: String,
    pub rows: Vec<DetailStatRow>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DetailTalents {
    pub combat: Vec<DetailCombatTalent>,
    pub passives: Vec<DetailPassiveTalent>,
    pub plan_label: String,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct CharacterDetail {
    pub identity: String,
    pub uid: String,
    pub name: String,
    pub title: String,
    pub muted: String,
    pub element_key: String,
    pub element_label: String,
    pub rarity: f64,
    pub level: f64,
    pub ascension: f64,
    pub constellation_level: f64,
    pub weapon_type_key: Option<String>,
    pub weapon_type_label: String,
    pub growth_key: String,
    pub element_line: String,
    pub level_line: String,
    pub constellation_line: String,
    pub talents_line: String,
    pub status: ProfileStatus,
    pub icon: Option<ProfileIconRef>,
    pub gacha_icon: Option<ProfileIconRef>,
    pub library_link: Option<LibraryLink>,
    pub proxy: CharacterDetailProxy,
    pub weapon: DetailWeapon,
    pub talents: DetailTalents,
    pub constellations: Vec<DetailConstellation>,
    pub stats: DetailStats,
    pub artifacts: ArtifactsSnapshot,
    pub presets: PresetsSnapshot,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct CharacterDetailProxy {
    pub status_line: String,
    pub detail_line: String,
    pub read_only_hint: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ProfileCounts {
    pub growth: f64,
    pub presets: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ProfileSnapshot {
    pub load_error: Option<String>,
    pub active_uid: Option<String>,
    pub proxy: ProfileProxyState,
    pub role_data: ProfileRoleData,
    pub counts: ProfileCounts,
    pub roster: RosterSnapshot,
    pub detail: Option<CharacterDetail>,
    pub planner: PlannerSnapshot,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ProfileSubscription {
    pub token: f64,
    pub snapshot: ProfileSnapshot,
}

/// Empty profile snapshot used before the bridge is installed.
pub(crate) fn empty_profile_snapshot() -> ProfileSnapshot {
    ProfileSnapshot {
        load_error: None,
        active_uid: None,
        proxy: ProfileProxyState {
            writable: false,
            label: "离线".to_owned(),
            detail: String::new(),
            read_only_hint: None,
        },
        role_data: ProfileRoleData {
            roster: 0.0,
            growth: 0.0,
            inventory: 0.0,
        },
        counts: ProfileCounts {
            growth: 0.0,
            presets: 0.0,
        },
        roster: RosterSnapshot {
            state: "noUid".to_owned(),
            error: None,
            status: None,
            cards: Vec::new(),
        },
        detail: None,
        planner: crate::planner::contracts::empty_planner_snapshot(),
    }
}

/// Converts one profile JSON projection into the typed bridge snapshot.
pub(crate) fn profile_snapshot_from_value(value: &Value) -> ProfileSnapshot {
    from_projection(value, "profile")
}

/// Converts one preset wear preview JSON projection into the typed response.
pub(crate) fn preset_wear_preview_from_value(value: &Value) -> PresetWearPreview {
    from_projection(value, "preset wear preview")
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
