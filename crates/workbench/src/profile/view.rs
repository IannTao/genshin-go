//! Shared view-state and projection view types for the profile domains.

use crate::encyclopedia::{Data, EntryRef};
use crate::inventory::{ArtifactSnapshotEntry, EquipmentProjection};
use crate::presets::{PresetSlotBinding, Slot, auto_wear::AutoWearSession};
use genshin_go_core::game_proxy::{
    GameProxyAccess, GameProxyStatus, protocol::Artifact as AgentArtifact,
};
use genshin_go_core::local_db::LocalDb;
use genshin_go_core::roster::Character;
use std::collections::BTreeMap;

#[derive(Clone, PartialEq)]
pub(crate) struct EditorState {
    pub(crate) preset_id: Option<i64>,
    pub(crate) character_guid: String,
    pub(crate) character_key: String,
    pub(crate) active_slot: Slot,
    pub(crate) slots: BTreeMap<Slot, PresetSlotBinding>,
    pub(crate) picker: Option<PickerState>,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            preset_id: None,
            character_guid: String::new(),
            character_key: String::new(),
            active_slot: Slot::Flower,
            slots: BTreeMap::new(),
            picker: None,
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct PickerState {
    pub(crate) slot: Slot,
    pub(crate) set_key: Option<String>,
    pub(crate) descending: bool,
}

#[derive(Clone, PartialEq)]
pub(crate) struct WearState {
    pub(crate) preset_id: i64,
    pub(crate) target_guid: String,
}

#[derive(Clone, PartialEq)]
pub(crate) struct RefreshedEquipment {
    pub(crate) character_guid: String,
    pub(crate) slots: Vec<genshin_go_core::game_proxy::EquippedSlot>,
}

pub(crate) struct Target {
    pub(crate) db: LocalDb,
    pub(crate) uid: String,
    pub(crate) identity: String,
    pub(crate) character: Character,
    pub(crate) roster: Vec<Character>,
}

pub(crate) struct DetailView<'a> {
    pub(crate) db: &'a LocalDb,
    pub(crate) uid: &'a str,
    pub(crate) character: &'a Character,
    pub(crate) roster: &'a [Character],
    pub(crate) source_ms: i64,
    pub(crate) data: Option<&'a Data>,
    pub(crate) equipment: &'a EquipmentProjection,
}

pub(crate) struct PresetCtx<'a> {
    pub(crate) view: &'a DetailView<'a>,
    pub(crate) warehouse: &'a [ArtifactSnapshotEntry],
    pub(crate) status: &'a GameProxyStatus,
    pub(crate) current_scene_id: Option<u32>,
    pub(crate) agent_artifacts: Option<&'a [AgentArtifact]>,
    pub(crate) auto_wear: &'a AutoWearSession,
    pub(crate) game_proxy: &'a GameProxyAccess,
}

pub(crate) struct Description {
    pub(crate) name: String,
    pub(crate) element: String,
    pub(crate) rarity: String,
    pub(crate) entry: Option<EntryRef>,
}
