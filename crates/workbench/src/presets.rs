//! UID-scoped artifact presets, slot bindings, automation settings, and wear results.
pub(crate) mod auto_wear;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "draft conversion keeps optimizer build and conflict helpers exercised by preset tests"
    )
)]
pub(crate) mod draft;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "storage entries are kept for the follow-up preset editing and wear tickets"
    )
)]
mod store;
#[cfg(all(test, target_os = "windows"))]
mod tests;
mod wear;

#[cfg_attr(
    not(test),
    expect(
        unused_imports,
        reason = "storage entries are kept for the follow-up preset editing and wear tickets"
    )
)]
pub(crate) use store::{
    auto_wear, clear_uid, delete_preset, global_auto_wear, list_character_presets, list_presets,
    read_preset, replace_slots, save_auto_wear, save_automation, save_global_auto_wear,
    save_global_auto_wear_summary, save_preset, save_result, update_preset,
};
pub(crate) use wear::{finish as finish_wear, resolve as resolve_wear};

/// One of the five artifact slots a preset can bind.
#[derive(
    Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Slot {
    Flower,
    Plume,
    Sands,
    Goblet,
    Circlet,
}

impl Slot {
    /// Every slot in the order the game displays them.
    pub(crate) const ALL: [Self; 5] = [
        Self::Flower,
        Self::Plume,
        Self::Sands,
        Self::Goblet,
        Self::Circlet,
    ];

    /// Returns the `GOOD` artifact slot key.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Flower => "flower",
            Self::Plume => "plume",
            Self::Sands => "sands",
            Self::Goblet => "goblet",
            Self::Circlet => "circlet",
        }
    }

    /// Returns the authoritative Chinese slot name.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Flower => artifact_engine::SlotKey::Flower.label(),
            Self::Plume => artifact_engine::SlotKey::Plume.label(),
            Self::Sands => artifact_engine::SlotKey::Sands.label(),
            Self::Goblet => artifact_engine::SlotKey::Goblet.label(),
            Self::Circlet => artifact_engine::SlotKey::Circlet.label(),
        }
    }

    /// Parses a persisted slot key.
    pub(crate) fn from_key(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.key() == value)
    }
}

/// A saved artifact instance bound to one preset slot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PresetSlotBinding {
    pub(crate) slot: Slot,
    pub(crate) instance_guid: String,
    /// Fingerprint recorded when the binding was created; empty for legacy rows.
    pub(crate) fingerprint: String,
    pub(crate) set_key: String,
    pub(crate) rarity: u8,
    pub(crate) level: u8,
    pub(crate) main_stat_key: String,
}

impl PresetSlotBinding {
    /// Returns the fingerprint expected from the agent before writing.
    pub(crate) fn expected_fingerprint(&self) -> &str {
        let fingerprint = self.fingerprint.trim();
        if fingerprint.is_empty() {
            self.instance_guid.as_str()
        } else {
            fingerprint
        }
    }
}

/// Per-preset automatic wear configuration.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Automation {
    pub(crate) enabled: bool,
    pub(crate) scene_ids: Vec<String>,
    pub(crate) team_members: Vec<String>,
}

/// Machine-wide, per-UID automatic wear switch and risk confirmation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct AutoWear {
    pub(crate) enabled: bool,
    pub(crate) risk_confirmed: bool,
}

/// One preset that conflicts with another preset in the same automatic wear trigger.
#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub(crate) struct PresetConflict {
    pub(crate) other_preset_id: i64,
    pub(crate) other_preset_name: String,
    pub(crate) other_character_name: String,
    #[serde(default)]
    pub(crate) shared_instances: usize,
    /// Both presets target the same character instance.
    #[serde(default)]
    pub(crate) same_character: bool,
}

impl PresetConflict {
    /// Formats the conflicting peer and why the two presets cannot run together.
    #[must_use]
    pub(crate) fn description(&self) -> String {
        use std::fmt::Write as _;

        let mut text = format!(
            "「{}」（{}）",
            self.other_preset_name, self.other_character_name
        );
        if self.same_character {
            text.push_str("同一角色命中");
            if self.shared_instances > 0 {
                let _ = write!(text, "，共享 {} 件圣遗物", self.shared_instances);
            }
        } else {
            let _ = write!(text, "共享 {} 件圣遗物", self.shared_instances);
        }
        text
    }
}

/// One preset executed during an automatic wear trigger.
#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub(crate) struct AutoWearEntry {
    pub(crate) preset_id: i64,
    pub(crate) preset_name: String,
    pub(crate) character_name: String,
    pub(crate) outcome: WearOutcome,
    pub(crate) affected_characters: Vec<String>,
    #[serde(default)]
    pub(crate) conflicts: Vec<PresetConflict>,
}

/// Summary of the latest automatic wear trigger, shown on the home card.
#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub(crate) struct AutoWearSummary {
    pub(crate) uid: String,
    pub(crate) scene_id: Option<u32>,
    pub(crate) entries: Vec<AutoWearEntry>,
    pub(crate) recorded_at: i64,
}

impl AutoWearSummary {
    /// Formats a concise Chinese summary suitable for the home status card.
    #[must_use]
    pub(crate) fn display_text(&self) -> String {
        use std::fmt::Write as _;

        let items = self
            .entries
            .iter()
            .map(|entry| {
                let mut text = format!(
                    "{}（{}）：{}",
                    entry.preset_name,
                    entry.character_name,
                    entry.outcome.label()
                );
                if entry.outcome == WearOutcome::Conflict {
                    if entry.conflicts.is_empty() {
                        text.push_str(" · 同组其他预设冲突，整组未执行");
                    } else {
                        let peers = entry
                            .conflicts
                            .iter()
                            .map(PresetConflict::description)
                            .collect::<Vec<_>>()
                            .join("；");
                        let _ = write!(text, " · 与 {peers}");
                    }
                } else if !entry.affected_characters.is_empty() {
                    let _ = write!(text, " · 转移自 {}", entry.affected_characters.join("、"));
                }
                text
            })
            .collect::<Vec<_>>()
            .join("；");
        let prefix = if self
            .entries
            .iter()
            .any(|entry| entry.outcome == WearOutcome::Conflict)
        {
            "整组放弃"
        } else {
            ""
        };
        match self.scene_id {
            Some(scene_id) if prefix.is_empty() => {
                format!("UID {} · 场景 {scene_id} · {items}", self.uid)
            }
            Some(scene_id) => {
                format!("UID {} · 场景 {scene_id} · {prefix} · {items}", self.uid)
            }
            None if prefix.is_empty() => format!("UID {} · {items}", self.uid),
            None => format!("UID {} · {prefix} · {items}", self.uid),
        }
    }
}

/// Machine-wide automatic wear master switch, risk confirmation, and latest summary.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct GlobalAutoWear {
    pub(crate) enabled: bool,
    pub(crate) risk_confirmed: bool,
    pub(crate) last_summary: Option<AutoWearSummary>,
}

/// The aggregate result of one manual or automatic wear.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WearOutcome {
    Complete,
    Partial,
    Failed,
    /// The automatic wear group was abandoned because its presets conflict.
    Conflict,
}

impl WearOutcome {
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::Conflict => "conflict",
        }
    }

    pub(crate) fn from_key(value: &str) -> Option<Self> {
        [Self::Complete, Self::Partial, Self::Failed, Self::Conflict]
            .into_iter()
            .find(|outcome| outcome.key() == value)
    }

    /// Returns the Chinese label shown in the preset card.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Complete => "完成",
            Self::Partial => "部分装备",
            Self::Failed => "失败",
            Self::Conflict => "冲突放弃",
        }
    }
}

/// The result for one bound slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SlotStatus {
    Equipped,
    Missing,
    FingerprintMismatch,
    Failed,
    Preserved,
    /// The automatic wear group was abandoned before writing this slot.
    Conflict,
}

impl SlotStatus {
    /// Returns the Chinese label shown in the preset result.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Equipped => "已装备",
            Self::Missing => "缺失",
            Self::FingerprintMismatch => "指纹不符",
            Self::Failed => "失败",
            Self::Preserved => "空位保留",
            Self::Conflict => "冲突未执行",
        }
    }
}

/// One slot's persisted wear result.
#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub(crate) struct SlotResult {
    pub(crate) slot: Slot,
    pub(crate) status: SlotStatus,
    pub(crate) detail: String,
}

/// The last wear result saved for a preset.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct WearResult {
    pub(crate) outcome: WearOutcome,
    pub(crate) slots: Vec<SlotResult>,
    pub(crate) affected_characters: Vec<String>,
    pub(crate) conflicts: Vec<PresetConflict>,
    pub(crate) recorded_at: i64,
}

/// A saved preset with its five possible slot bindings.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Preset {
    pub(crate) id: i64,
    pub(crate) uid: String,
    pub(crate) character_guid: String,
    pub(crate) config_id: String,
    pub(crate) character_name: String,
    pub(crate) name: String,
    pub(crate) slots: Vec<PresetSlotBinding>,
    pub(crate) automation: Automation,
    pub(crate) result: Option<WearResult>,
}

impl Preset {
    /// Returns the binding for `slot`, if the preset does not leave it empty.
    pub(crate) fn slot(&self, slot: Slot) -> Option<&PresetSlotBinding> {
        self.slots.iter().find(|binding| binding.slot == slot)
    }
}

/// The values required to create a preset.
pub(crate) struct PresetDraft {
    pub(crate) uid: String,
    pub(crate) character_guid: String,
    pub(crate) config_id: String,
    pub(crate) character_name: String,
    pub(crate) name: String,
    pub(crate) slots: Vec<PresetSlotBinding>,
}
