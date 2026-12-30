//! Pure offline conversion from optimizer assignments to preset draft bindings.
//!
//! These helpers never write game memory, touch the database, or trigger wear.
//! They map a single-character optimizer build into the existing
//! [`PresetSlotBinding`] and [`PresetDraft`] shapes and report missing slots,
//! missing warehouse instances, borrowed artifacts, and instances shared with
//! saved presets.

use std::collections::HashSet;

use artifact_engine::{OptimizedBuild, SlotAssignment, SlotKey};

use super::{Preset, PresetDraft, PresetSlotBinding, Slot, store::validate_slots};
use crate::inventory::ArtifactSnapshotEntry;

/// Non-blocking hint surfaced before saving an optimizer result as a preset.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum PresetDraftHint {
    /// The optimizer result does not cover one of the five slots.
    MissingSlot {
        /// Slot without an assignment.
        slot: Slot,
    },
    /// The bound artifact identity is absent from the current warehouse snapshot.
    MissingArtifact {
        /// Slot whose binding is missing from the warehouse.
        slot: Slot,
        /// Missing instance identity.
        instance_guid: String,
    },
    /// The binding borrows an artifact currently owned by another character.
    BorrowedArtifact {
        /// Slot bound to the borrowed artifact.
        slot: Slot,
        /// Current owner character key.
        owner: String,
    },
    /// Another saved preset already binds the same artifact instance.
    SharedWithPreset {
        /// Slot sharing the instance.
        slot: Slot,
        /// Other preset identity.
        preset_id: i64,
        /// Other preset display name.
        preset_name: String,
        /// Other preset character display name.
        character_name: String,
        /// Whether the other preset targets the same character.
        same_character: bool,
    },
}

/// Converted preset slots plus offline hints for the save-as-preset action.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PresetDraftConversion {
    pub(crate) slots: Vec<PresetSlotBinding>,
    pub(crate) hints: Vec<PresetDraftHint>,
}

impl PresetDraftConversion {
    /// Returns whether any piece is missing from the warehouse or the result.
    pub(crate) fn has_missing(&self) -> bool {
        self.hints.iter().any(|hint| {
            matches!(
                hint,
                PresetDraftHint::MissingSlot { .. } | PresetDraftHint::MissingArtifact { .. }
            )
        })
    }

    /// Returns whether another saved preset shares a bound instance.
    pub(crate) fn has_conflict(&self) -> bool {
        self.hints
            .iter()
            .any(|hint| matches!(hint, PresetDraftHint::SharedWithPreset { .. }))
    }
}

/// Identity fields required to construct an artifact preset draft.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PresetDraftMetadata<'a> {
    pub(crate) uid: &'a str,
    pub(crate) character_guid: &'a str,
    pub(crate) config_id: &'a str,
    pub(crate) character_name: &'a str,
    pub(crate) name: &'a str,
}

/// Converts one solved optimizer build into a validated preset conversion.
pub(crate) fn convert_optimizer_build(
    build: &OptimizedBuild,
    target_character_guid: &str,
    warehouse: &[ArtifactSnapshotEntry],
    existing_presets: &[Preset],
) -> Result<PresetDraftConversion, String> {
    convert_assignments(
        &build.assignments,
        target_character_guid,
        warehouse,
        existing_presets,
    )
}

/// Converts solved slot assignments into preset bindings with offline hints.
pub(crate) fn convert_assignments(
    assignments: &[SlotAssignment],
    target_character_guid: &str,
    warehouse: &[ArtifactSnapshotEntry],
    existing_presets: &[Preset],
) -> Result<PresetDraftConversion, String> {
    let slots = bindings_from_assignments(assignments)?;
    let mut hints = Vec::new();
    let mut present_slots = HashSet::new();
    for binding in &slots {
        present_slots.insert(binding.slot);
    }
    for slot in Slot::ALL {
        if !present_slots.contains(&slot) {
            hints.push(PresetDraftHint::MissingSlot { slot });
        }
    }
    for binding in &slots {
        if !warehouse.is_empty()
            && !warehouse
                .iter()
                .any(|entry| entry.instance_guid == binding.instance_guid)
        {
            hints.push(PresetDraftHint::MissingArtifact {
                slot: binding.slot,
                instance_guid: binding.instance_guid.clone(),
            });
        }
        if let Some(assignment) = assignments
            .iter()
            .find(|assignment| preset_slot(assignment.slot) == binding.slot)
            && let Some(owner) = &assignment.borrowed_from
        {
            hints.push(PresetDraftHint::BorrowedArtifact {
                slot: binding.slot,
                owner: owner.as_str().to_owned(),
            });
        }
        for preset in existing_presets {
            if !preset
                .slots
                .iter()
                .any(|bound| bound.instance_guid.trim() == binding.instance_guid.trim())
            {
                continue;
            }
            let same_character = !target_character_guid.trim().is_empty()
                && target_character_guid.trim() == preset.character_guid.trim();
            hints.push(PresetDraftHint::SharedWithPreset {
                slot: binding.slot,
                preset_id: preset.id,
                preset_name: preset.name.clone(),
                character_name: preset.character_name.clone(),
                same_character,
            });
        }
    }
    Ok(PresetDraftConversion { slots, hints })
}

/// Maps optimizer assignments into validated preset bindings in slot order.
pub(crate) fn bindings_from_assignments(
    assignments: &[SlotAssignment],
) -> Result<Vec<PresetSlotBinding>, String> {
    let mut slots = HashSet::new();
    let mut bindings = Vec::with_capacity(assignments.len());
    for assignment in assignments {
        let slot = preset_slot(assignment.slot);
        if !slots.insert(slot) {
            return Err("同一部位不能绑定多件圣遗物".into());
        }
        let instance_guid = assignment.artifact_id.as_str().to_owned();
        bindings.push(PresetSlotBinding {
            slot,
            fingerprint: instance_guid.clone(),
            instance_guid,
            set_key: assignment.set_key.as_str().to_owned(),
            rarity: assignment.rarity,
            level: assignment.level,
            main_stat_key: assignment.main_stat.as_key().to_owned(),
        });
    }
    bindings.sort_by_key(|binding| slot_rank(binding.slot));
    validate_slots(&bindings)?;
    Ok(bindings)
}

/// Validates a preset draft's metadata and slot bindings without writing.
pub(crate) fn validate_preset_draft(draft: &PresetDraft) -> Result<(), String> {
    if draft.name.trim().is_empty() {
        return Err("请输入圣遗物预设名称".into());
    }
    if draft.character_guid.trim().is_empty() {
        return Err("圣遗物预设缺少角色实例".into());
    }
    if draft.config_id.trim().is_empty() {
        return Err("圣遗物预设缺少角色配置标识".into());
    }
    if draft.character_name.trim().is_empty() {
        return Err("圣遗物预设缺少角色名称".into());
    }
    validate_slots(&draft.slots)
}

/// Builds a validated [`PresetDraft`] from a conversion and identity metadata.
pub(crate) fn preset_draft_from_conversion(
    conversion: &PresetDraftConversion,
    metadata: PresetDraftMetadata<'_>,
) -> Result<PresetDraft, String> {
    let draft = PresetDraft {
        uid: metadata.uid.trim().to_owned(),
        character_guid: metadata.character_guid.trim().to_owned(),
        config_id: metadata.config_id.trim().to_owned(),
        character_name: metadata.character_name.trim().to_owned(),
        name: metadata.name.trim().to_owned(),
        slots: conversion.slots.clone(),
    };
    validate_preset_draft(&draft)?;
    if draft.uid.is_empty() {
        return Err("圣遗物预设缺少数据空间标识".into());
    }
    Ok(draft)
}

fn preset_slot(slot: SlotKey) -> Slot {
    match slot {
        SlotKey::Flower => Slot::Flower,
        SlotKey::Plume => Slot::Plume,
        SlotKey::Sands => Slot::Sands,
        SlotKey::Goblet => Slot::Goblet,
        SlotKey::Circlet => Slot::Circlet,
    }
}

const fn slot_rank(slot: Slot) -> usize {
    match slot {
        Slot::Flower => 0,
        Slot::Plume => 1,
        Slot::Sands => 2,
        Slot::Goblet => 3,
        Slot::Circlet => 4,
    }
}
