//! Resolves preset slot bindings into per-slot agent commands and merges the report.
use super::{PresetSlotBinding, Slot, SlotResult, SlotStatus, WearOutcome};

use genshin_go_core::game_proxy::{
    WearCommand, WearReport, WearSlotCommand, WearSlotStatus,
    protocol::{Artifact as AgentArtifact, ArtifactSlot},
};

/// One slot of a resolved wear request.
pub(crate) enum SlotPlan {
    /// The slot is already decided without writing to the game.
    Settled(SlotResult),
    /// The slot is ready to be sent to the agent.
    Ready {
        slot: Slot,
        command: WearSlotCommand,
    },
}

/// One read-only preview row for a slot before a wear command is sent.
pub(crate) struct WearPreviewSlot {
    pub(crate) slot: Slot,
    pub(crate) ready: bool,
    pub(crate) detail: String,
}

/// A preset resolved against the agent's current artifact warehouse.
pub(crate) struct WearResolution {
    pub(crate) target_guid: u64,
    pub(crate) slots: Vec<SlotPlan>,
    pub(crate) affected_guids: Vec<u64>,
}

impl WearResolution {
    /// Projects every slot into a read-only pre-wear preview row.
    pub(crate) fn preview_slots(&self) -> Vec<WearPreviewSlot> {
        self.slots
            .iter()
            .map(|plan| match plan {
                SlotPlan::Settled(result) => WearPreviewSlot {
                    slot: result.slot,
                    ready: false,
                    detail: format!("{}：{}", result.status.label(), result.detail),
                },
                SlotPlan::Ready { slot, .. } => WearPreviewSlot {
                    slot: *slot,
                    ready: true,
                    detail: "将穿戴该部位圣遗物".to_owned(),
                },
            })
            .collect()
    }
    /// Returns the commands that still need to be executed, or `None` when every
    /// non-empty slot is already settled as missing or fingerprint mismatch.
    pub(crate) fn command(&self) -> Option<WearCommand> {
        let slots: Vec<WearSlotCommand> = self
            .slots
            .iter()
            .filter_map(|plan| match plan {
                SlotPlan::Ready { command, .. } => Some(command.clone()),
                SlotPlan::Settled(_) => None,
            })
            .collect();
        if slots.is_empty() {
            None
        } else {
            Some(WearCommand {
                character_guid: self.target_guid,
                slots,
            })
        }
    }
}

/// Resolves every non-empty preset slot against the agent artifact snapshot.
pub(crate) fn resolve(
    target_guid: u64,
    bindings: &[PresetSlotBinding],
    artifacts: &[AgentArtifact],
) -> WearResolution {
    let mut affected_guids = Vec::new();
    let mut slots = Vec::with_capacity(Slot::ALL.len());
    for slot in Slot::ALL {
        let Some(binding) = bindings.iter().find(|binding| binding.slot == slot) else {
            slots.push(SlotPlan::Settled(preserved(slot)));
            continue;
        };
        let Ok(artifact_guid) = binding.instance_guid.trim().parse::<u64>() else {
            slots.push(SlotPlan::Settled(missing(
                slot,
                "缺失：实例标识无法识别，请重新从代理仓库选择",
            )));
            continue;
        };
        let Some(artifact) = artifacts
            .iter()
            .find(|artifact| artifact.guid == artifact_guid)
        else {
            slots.push(SlotPlan::Settled(missing(
                slot,
                "缺失：代理仓库中找不到该实例",
            )));
            continue;
        };
        if artifact.fingerprint != binding.expected_fingerprint() {
            slots.push(SlotPlan::Settled(fingerprint_mismatch(slot)));
            continue;
        }
        let affected_by = artifact.equipped_by.filter(|owner| *owner != target_guid);
        if let Some(owner) = affected_by
            && !affected_guids.contains(&owner)
        {
            affected_guids.push(owner);
        }
        slots.push(SlotPlan::Ready {
            slot,
            command: WearSlotCommand {
                slot: agent_slot(slot),
                artifact_guid,
                fingerprint: artifact.fingerprint.clone(),
            },
        });
    }
    WearResolution {
        target_guid,
        slots,
        affected_guids,
    }
}

/// Merges the agent report into the resolved plans and computes the preset outcome.
pub(crate) fn finish(
    resolution: &WearResolution,
    report: &Result<WearReport, String>,
) -> (WearOutcome, Vec<SlotResult>) {
    let slots = resolution
        .slots
        .iter()
        .map(|plan| match plan {
            SlotPlan::Settled(result) => result.clone(),
            SlotPlan::Ready { slot, command } => match report {
                Err(error) => failed(*slot, error.clone()),
                Ok(report) => report
                    .slots
                    .iter()
                    .find(|result| result.slot == command.slot)
                    .map_or_else(
                        || failed(*slot, "代理未返回该部位结果"),
                        |result| SlotResult {
                            slot: *slot,
                            status: status_from(result.status),
                            detail: result_detail(result.status, &result.detail),
                        },
                    ),
            },
        })
        .collect::<Vec<_>>();
    (outcome(&slots), slots)
}

fn outcome(slots: &[SlotResult]) -> WearOutcome {
    let considered = slots
        .iter()
        .filter(|slot| slot.status != SlotStatus::Preserved)
        .count();
    let equipped = slots
        .iter()
        .filter(|slot| slot.status == SlotStatus::Equipped)
        .count();
    if considered > 0 && equipped == considered {
        WearOutcome::Complete
    } else if equipped == 0 {
        WearOutcome::Failed
    } else {
        WearOutcome::Partial
    }
}

fn preserved(slot: Slot) -> SlotResult {
    SlotResult {
        slot,
        status: SlotStatus::Preserved,
        detail: "空位：保留原装备".into(),
    }
}

fn missing(slot: Slot, detail: &str) -> SlotResult {
    SlotResult {
        slot,
        status: SlotStatus::Missing,
        detail: detail.into(),
    }
}

fn fingerprint_mismatch(slot: Slot) -> SlotResult {
    SlotResult {
        slot,
        status: SlotStatus::FingerprintMismatch,
        detail: "指纹不符：实例已发生变化".into(),
    }
}

fn failed(slot: Slot, detail: impl Into<String>) -> SlotResult {
    let detail = detail.into();
    SlotResult {
        slot,
        status: SlotStatus::Failed,
        detail: if detail.is_empty() {
            "执行失败".into()
        } else {
            detail
        },
    }
}

fn status_from(status: WearSlotStatus) -> SlotStatus {
    match status {
        WearSlotStatus::Equipped => SlotStatus::Equipped,
        WearSlotStatus::Missing => SlotStatus::Missing,
        WearSlotStatus::FingerprintMismatch => SlotStatus::FingerprintMismatch,
        WearSlotStatus::Failed => SlotStatus::Failed,
    }
}

fn result_detail(status: WearSlotStatus, detail: &str) -> String {
    if detail.trim().is_empty() {
        match status {
            WearSlotStatus::Equipped => "已装备".into(),
            WearSlotStatus::Missing => "缺失：代理执行时找不到该实例".into(),
            WearSlotStatus::FingerprintMismatch => "指纹不符：实例已发生变化".into(),
            WearSlotStatus::Failed => "执行失败".into(),
        }
    } else {
        detail.to_owned()
    }
}

fn agent_slot(slot: Slot) -> ArtifactSlot {
    match slot {
        Slot::Flower => ArtifactSlot::Flower,
        Slot::Plume => ArtifactSlot::Plume,
        Slot::Sands => ArtifactSlot::Sands,
        Slot::Goblet => ArtifactSlot::Goblet,
        Slot::Circlet => ArtifactSlot::Circlet,
    }
}
