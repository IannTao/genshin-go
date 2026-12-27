//! Scene and team automatic artifact wear evaluation, persistence, and session state.

use super::{
    AutoWear, AutoWearEntry, AutoWearSummary, GlobalAutoWear, Preset, PresetConflict, Slot,
    SlotResult, SlotStatus, WearOutcome, WearResult, finish_wear, global_auto_wear, list_presets,
    resolve_wear, save_global_auto_wear, save_global_auto_wear_summary, save_result,
};
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Encyclopedia},
    game_proxy::{GameProxyAccess, WearReport, protocol::AgentEvent},
    local_db::LocalDb,
};
use nsh_core::element::desktop::on_app_quit;
use nsh_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
};

/// Maximum number of teammates selectable alongside the preset's own character.
pub(crate) const MAX_TEAMMATES: usize = 3;

/// Parses and canonicalizes one numeric scene ID.
pub(crate) fn parse_scene_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("请输入场景编号".into());
    }
    let parsed: u32 = trimmed
        .parse()
        .map_err(|_| "场景编号必须为非负整数".to_owned())?;
    Ok(parsed.to_string())
}

/// Validates and deduplicates a scene ID list while preserving order.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by automation tests and validation")
)]
pub(crate) fn normalize_scene_ids(ids: &[String]) -> Result<Vec<String>, String> {
    let mut normalized = Vec::with_capacity(ids.len());
    let mut seen = BTreeSet::new();
    for raw in ids {
        let scene = parse_scene_id(raw)?;
        if seen.insert(scene.clone()) {
            normalized.push(scene);
        }
    }
    Ok(normalized)
}

/// Adds one scene ID into an existing list with validation and deduplication.
pub(crate) fn add_scene_id(existing: &[String], raw: &str) -> Result<Vec<String>, String> {
    let scene = parse_scene_id(raw)?;
    let mut next = Vec::with_capacity(existing.len() + 1);
    let mut seen = BTreeSet::new();
    for item in existing {
        let trimmed = item.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_owned()) {
            next.push(trimmed.to_owned());
        }
    }
    if seen.insert(scene.clone()) {
        next.push(scene);
    }
    Ok(next)
}

/// Removes one scene ID from an existing list.
pub(crate) fn remove_scene_id(existing: &[String], target: &str) -> Vec<String> {
    let target = target.trim();
    existing
        .iter()
        .filter(|item| item.trim() != target)
        .cloned()
        .collect()
}

/// Validates, deduplicates, and caps the teammate GUID list for one preset character.
pub(crate) fn normalize_team_members(
    character_guid: &str,
    members: &[String],
) -> Result<Vec<String>, String> {
    let self_guid = character_guid.trim();
    let mut normalized = Vec::with_capacity(members.len());
    let mut seen = BTreeSet::new();
    for member in members {
        let trimmed = member.trim();
        if trimmed.is_empty() || trimmed == self_guid {
            continue;
        }
        if seen.insert(trimmed.to_owned()) {
            normalized.push(trimmed.to_owned());
        }
    }
    if normalized.len() > MAX_TEAMMATES {
        return Err(format!(
            "队伍条件除预设角色外最多选择 {MAX_TEAMMATES} 名队友"
        ));
    }
    Ok(normalized)
}

/// Toggles one teammate in or out of a preset's team condition.
pub(crate) fn toggle_team_member(
    character_guid: &str,
    existing: &[String],
    member_guid: &str,
) -> Result<Vec<String>, String> {
    let self_guid = character_guid.trim();
    let member_guid = member_guid.trim();
    if member_guid.is_empty() || member_guid == self_guid {
        return normalize_team_members(character_guid, existing);
    }
    let mut next = normalize_team_members(character_guid, existing)?;
    if let Some(pos) = next.iter().position(|item| item == member_guid) {
        next.remove(pos);
        return Ok(next);
    }
    if next.len() >= MAX_TEAMMATES {
        return Err(format!(
            "队伍条件除预设角色外最多选择 {MAX_TEAMMATES} 名队友"
        ));
    }
    next.push(member_guid.to_owned());
    Ok(next)
}

/// Reports whether a preset's scene and team conditions match the live context.
#[must_use]
pub(crate) fn matches_conditions(preset: &Preset, scene_id: Option<u32>, team: &[u64]) -> bool {
    let scene_ok = if preset.automation.scene_ids.is_empty() {
        true
    } else {
        scene_id.is_some_and(|current| {
            let current = current.to_string();
            preset
                .automation
                .scene_ids
                .iter()
                .any(|saved| saved.trim() == current)
        })
    };
    if !scene_ok {
        return false;
    }

    let self_guid = preset.character_guid.trim();
    let teammates: BTreeSet<&str> = preset
        .automation
        .team_members
        .iter()
        .map(|member| member.trim())
        .filter(|member| !member.is_empty() && *member != self_guid)
        .collect();
    if teammates.is_empty() {
        return true;
    }

    let mut expected: BTreeSet<String> = teammates.into_iter().map(str::to_owned).collect();
    if !self_guid.is_empty() {
        expected.insert(self_guid.to_owned());
    }
    let actual: BTreeSet<String> = team.iter().map(u64::to_string).collect();
    actual == expected
}

/// Order-independent deduplication signature for one automatic wear evaluation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TriggerSignature {
    pub(crate) uid: String,
    pub(crate) scene_id: Option<u32>,
    pub(crate) team: Vec<u64>,
}

impl TriggerSignature {
    /// Creates a canonical signature with sorted, deduplicated team GUIDs.
    #[must_use]
    pub(crate) fn new(uid: String, scene_id: Option<u32>, mut team: Vec<u64>) -> Self {
        team.sort_unstable();
        team.dedup();
        Self {
            uid,
            scene_id,
            team,
        }
    }
}

/// Stateful coalescing and deduplication tracker for automatic wear triggers.
#[derive(Clone, Debug, Default)]
pub(crate) struct TriggerTracker {
    active_uid: Option<String>,
    uid_seen: bool,
    scene_id: Option<u32>,
    team: Vec<u64>,
    last_evaluated: Option<TriggerSignature>,
    stopped: bool,
}

impl TriggerTracker {
    /// Marks the tracker permanently stopped after launcher shutdown.
    pub(crate) fn stop(&mut self) {
        self.stopped = true;
        self.reset_connection();
    }

    /// Clears the last evaluated signature when preset automation rules change.
    pub(crate) fn invalidate_evaluation(&mut self) {
        self.last_evaluated = None;
    }

    /// Coalesces one batch of agent events and returns a trigger signature when evaluation should run.
    pub(crate) fn observe(
        &mut self,
        writable: bool,
        global_enabled: bool,
        snapshot_uid: Option<String>,
        snapshot_scene: Option<u32>,
        snapshot_team: Vec<u64>,
        events: &[AgentEvent],
    ) -> Option<TriggerSignature> {
        if self.stopped {
            return None;
        }
        if !writable {
            self.reset_connection();
            return None;
        }

        let prev_uid = self.active_uid.clone();
        let prev_scene = self.scene_id;
        let prev_team = self.team.clone();

        if events.is_empty() {
            if let Some(uid) = snapshot_uid {
                self.active_uid = Some(uid);
            }
            if snapshot_scene.is_some() {
                self.scene_id = snapshot_scene;
            }
            if !snapshot_team.is_empty() {
                self.team = canonical_team(snapshot_team);
            }
        } else {
            if self.active_uid.is_none()
                && let Some(uid) = snapshot_uid
            {
                self.active_uid = Some(uid);
            }
            if self.scene_id.is_none() && snapshot_scene.is_some() {
                self.scene_id = snapshot_scene;
            }
            if self.team.is_empty() && !snapshot_team.is_empty() {
                self.team = canonical_team(snapshot_team);
            }
            for event in events {
                match event {
                    AgentEvent::UidReadable { uid } => {
                        self.active_uid = Some(uid.to_string());
                    }
                    AgentEvent::SceneChanged { scene_id } => {
                        self.scene_id = Some(*scene_id);
                    }
                    AgentEvent::TeamChanged { members } => {
                        self.team = canonical_team(members.clone());
                    }
                }
            }
        }

        if !global_enabled {
            self.last_evaluated = None;
            return None;
        }

        let uid = self.active_uid.clone()?;
        let uid_became_readable = !self.uid_seen
            || prev_uid.as_deref() != Some(uid.as_str())
            || events
                .iter()
                .any(|event| matches!(event, AgentEvent::UidReadable { .. }));
        let scene_changed = self.scene_id != prev_scene
            || events
                .iter()
                .any(|event| matches!(event, AgentEvent::SceneChanged { .. }));
        let team_changed = self.team != prev_team
            || events
                .iter()
                .any(|event| matches!(event, AgentEvent::TeamChanged { .. }));

        if !uid_became_readable && !scene_changed && !team_changed {
            return None;
        }

        let signature = TriggerSignature::new(uid, self.scene_id, self.team.clone());
        if self.uid_seen && self.last_evaluated.as_ref() == Some(&signature) {
            return None;
        }
        self.uid_seen = true;
        self.last_evaluated = Some(signature.clone());
        Some(signature)
    }

    fn reset_connection(&mut self) {
        self.active_uid = None;
        self.uid_seen = false;
        self.scene_id = None;
        self.team.clear();
        self.last_evaluated = None;
    }
}

fn canonical_team(mut team: Vec<u64>) -> Vec<u64> {
    team.sort_unstable();
    team.dedup();
    team
}

/// Detects conflicts between the presets matched by one automatic wear trigger.
///
/// Every returned list is aligned with `presets`. A pair conflicts when their saved
/// bindings share at least one artifact instance, or when both target the same
/// character instance. Bindings are used instead of the live warehouse so missing
/// instances still count as occupied.
#[must_use]
pub(crate) fn detect_conflicts(
    presets: &[Preset],
    character_names: &[(u64, String)],
) -> Vec<Vec<PresetConflict>> {
    let bindings: Vec<BTreeSet<&str>> = presets
        .iter()
        .map(|preset| {
            preset
                .slots
                .iter()
                .map(|binding| binding.instance_guid.trim())
                .filter(|instance| !instance.is_empty())
                .collect()
        })
        .collect();
    (0..presets.len())
        .map(|index| {
            (0..presets.len())
                .filter(|other| *other != index)
                .filter_map(|other| {
                    let shared_instances = bindings[index].intersection(&bindings[other]).count();
                    let same_character = {
                        let left = presets[index].character_guid.trim();
                        !left.is_empty() && left == presets[other].character_guid.trim()
                    };
                    (shared_instances > 0 || same_character).then(|| PresetConflict {
                        other_preset_id: presets[other].id,
                        other_preset_name: presets[other].name.clone(),
                        other_character_name: resolve_character_name(
                            &presets[other],
                            character_names,
                        ),
                        shared_instances,
                        same_character,
                    })
                })
                .collect()
        })
        .collect()
}

/// Evaluates and executes every enabled preset of `signature.uid` matching the trigger.
///
/// Only presets belonging to the agent-reported `signature.uid` are read, so
/// switching the browsed UID in the UI never alters automatic wear. Achievement
/// or profile sync is not required.
pub(crate) fn execute_trigger(
    db: &LocalDb,
    proxy: &GameProxyAccess,
    encyclopedia: Option<&Encyclopedia>,
    signature: &TriggerSignature,
) -> Result<Option<AutoWearSummary>, String> {
    let presets = list_presets(db, &signature.uid)?;
    let matched: Vec<Preset> = presets
        .into_iter()
        .filter(|preset| {
            preset.automation.enabled
                && matches_conditions(preset, signature.scene_id, &signature.team)
        })
        .collect();
    if matched.is_empty() {
        return Ok(None);
    }

    let character_names = load_character_names(db, &signature.uid, encyclopedia);
    let recorded_at = chrono::Utc::now().timestamp();
    let conflicts = detect_conflicts(&matched, &character_names);
    let mut entries = Vec::with_capacity(matched.len());

    if conflicts.iter().any(|peers| !peers.is_empty()) {
        for (preset, peers) in matched.iter().zip(conflicts) {
            entries.push(save_conflict_entry(
                db,
                &signature.uid,
                preset,
                resolve_character_name(preset, &character_names),
                &peers,
                recorded_at,
            )?);
        }
    } else {
        for preset in matched {
            entries.push(execute_one_preset(
                db,
                proxy,
                &signature.uid,
                &preset,
                &character_names,
                recorded_at,
            )?);
        }
    }

    let summary = AutoWearSummary {
        uid: signature.uid.clone(),
        scene_id: signature.scene_id,
        entries,
        recorded_at,
    };
    save_global_auto_wear_summary(db, Some(&summary))?;
    Ok(Some(summary))
}

fn execute_one_preset(
    db: &LocalDb,
    proxy: &GameProxyAccess,
    uid: &str,
    preset: &Preset,
    character_names: &[(u64, String)],
    recorded_at: i64,
) -> Result<AutoWearEntry, String> {
    let character_name = resolve_character_name(preset, character_names);
    let Ok(target_guid) = preset.character_guid.trim().parse::<u64>() else {
        return save_failed_entry(
            db,
            uid,
            preset,
            character_name,
            "预设角色缺少有效游戏内实例编号",
            recorded_at,
        );
    };
    let artifacts = match proxy.artifacts() {
        Ok(artifacts) => artifacts,
        Err(error) => {
            return save_failed_entry(
                db,
                uid,
                preset,
                character_name,
                &format!("无法读取代理圣遗物仓库：{error}"),
                recorded_at,
            );
        }
    };

    let resolution = resolve_wear(target_guid, &preset.slots, &artifacts);
    let report = match resolution.command() {
        Some(command) => proxy.wear(command),
        None => Ok(WearReport { slots: Vec::new() }),
    };
    let (outcome, slots) = finish_wear(&resolution, &report);
    let affected_characters: Vec<String> = resolution
        .affected_guids
        .iter()
        .map(|guid| {
            character_names
                .iter()
                .find(|(candidate, _)| candidate == guid)
                .map_or_else(|| guid.to_string(), |(_, name)| name.clone())
        })
        .collect();
    save_result(
        db,
        uid,
        preset.id,
        &WearResult {
            outcome,
            slots,
            affected_characters: affected_characters.clone(),
            conflicts: Vec::new(),
            recorded_at,
        },
    )?;
    Ok(AutoWearEntry {
        preset_id: preset.id,
        preset_name: preset.name.clone(),
        character_name,
        outcome,
        affected_characters,
        conflicts: Vec::new(),
    })
}

fn save_conflict_entry(
    db: &LocalDb,
    uid: &str,
    preset: &Preset,
    character_name: String,
    conflicts: &[PresetConflict],
    recorded_at: i64,
) -> Result<AutoWearEntry, String> {
    let detail = if conflicts.is_empty() {
        "冲突：同组其他预设冲突，整组放弃，未写入游戏"
    } else {
        "冲突：整组放弃，未写入游戏"
    };
    let slots = Slot::ALL
        .into_iter()
        .map(|slot| match preset.slot(slot) {
            Some(_) => SlotResult {
                slot,
                status: SlotStatus::Conflict,
                detail: detail.to_owned(),
            },
            None => SlotResult {
                slot,
                status: SlotStatus::Preserved,
                detail: "空位：保留原装备".into(),
            },
        })
        .collect();
    save_result(
        db,
        uid,
        preset.id,
        &WearResult {
            outcome: WearOutcome::Conflict,
            slots,
            affected_characters: Vec::new(),
            conflicts: conflicts.to_vec(),
            recorded_at,
        },
    )?;
    Ok(AutoWearEntry {
        preset_id: preset.id,
        preset_name: preset.name.clone(),
        character_name,
        outcome: WearOutcome::Conflict,
        affected_characters: Vec::new(),
        conflicts: conflicts.to_vec(),
    })
}

fn save_failed_entry(
    db: &LocalDb,
    uid: &str,
    preset: &Preset,
    character_name: String,
    reason: &str,
    recorded_at: i64,
) -> Result<AutoWearEntry, String> {
    let slots = super::Slot::ALL
        .into_iter()
        .map(|slot| match preset.slot(slot) {
            Some(_) => super::SlotResult {
                slot,
                status: super::SlotStatus::Failed,
                detail: reason.to_owned(),
            },
            None => super::SlotResult {
                slot,
                status: super::SlotStatus::Preserved,
                detail: "空位：保留原装备".into(),
            },
        })
        .collect();
    save_result(
        db,
        uid,
        preset.id,
        &WearResult {
            outcome: WearOutcome::Failed,
            slots,
            affected_characters: Vec::new(),
            conflicts: Vec::new(),
            recorded_at,
        },
    )?;
    Ok(AutoWearEntry {
        preset_id: preset.id,
        preset_name: preset.name.clone(),
        character_name,
        outcome: WearOutcome::Failed,
        affected_characters: Vec::new(),
        conflicts: Vec::new(),
    })
}

fn load_character_names(
    db: &LocalDb,
    uid: &str,
    encyclopedia: Option<&Encyclopedia>,
) -> Vec<(u64, String)> {
    let Ok(Some(roster)) = crate::roster::load(db, uid) else {
        return Vec::new();
    };
    let data = encyclopedia.and_then(|encyclopedia| encyclopedia.data().ok());
    roster
        .characters
        .iter()
        .filter_map(|character| {
            let guid = character
                .guid
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .and_then(|value| value.parse::<u64>().ok())?;
            let name = data
                .as_deref()
                .and_then(|data| {
                    data.by_good_key(&character.key)
                        .filter(|entry| entry.category() == EncyclopediaCategory::Characters)
                        .map(|entry| data.name(entry).to_owned())
                })
                .unwrap_or_else(|| character.key.clone());
            Some((guid, name))
        })
        .collect()
}

fn resolve_character_name(preset: &Preset, character_names: &[(u64, String)]) -> String {
    if let Ok(guid) = preset.character_guid.trim().parse::<u64>()
        && let Some((_, name)) = character_names
            .iter()
            .find(|(candidate, _)| *candidate == guid)
    {
        return name.clone();
    }
    preset.character_name.clone()
}

/// Shared launcher-scoped automatic wear controller.
#[derive(Clone)]
pub(crate) struct AutoWearSession {
    db: Option<LocalDb>,
    proxy: GameProxyAccess,
    encyclopedia: Option<Encyclopedia>,
    state: Signal<GlobalAutoWear>,
    confirming: Signal<bool>,
    error: Signal<Option<String>>,
    presets_revision: Signal<u64>,
    stopped: Rc<Cell<bool>>,
    tracker: Rc<RefCell<TriggerTracker>>,
}

impl AutoWearSession {
    /// Builds a signal-only session for profile bridge tests without launcher effects.
    #[cfg(test)]
    pub(crate) fn for_tests(
        db: Option<LocalDb>,
        proxy: GameProxyAccess,
        encyclopedia: Option<Encyclopedia>,
    ) -> Self {
        Self {
            db,
            proxy,
            encyclopedia,
            state: signal(GlobalAutoWear::default()),
            confirming: signal(false),
            error: signal(None),
            presets_revision: signal(0_u64),
            stopped: Rc::new(Cell::new(false)),
            tracker: Rc::new(RefCell::new(TriggerTracker::default())),
        }
    }

    /// Opens persisted global automatic wear settings and subscribes to proxy triggers.
    pub(crate) fn new(
        db: Option<LocalDb>,
        proxy: GameProxyAccess,
        encyclopedia: Option<Encyclopedia>,
    ) -> Self {
        let (initial, initial_error) = match db.as_ref() {
            Some(db) => match global_auto_wear(db) {
                Ok(state) => (state, None),
                Err(error) => (GlobalAutoWear::default(), Some(error)),
            },
            None => (GlobalAutoWear::default(), None),
        };
        let session = Self {
            db,
            proxy,
            encyclopedia,
            state: signal(initial),
            confirming: signal(false),
            error: signal(initial_error),
            presets_revision: signal(0_u64),
            stopped: Rc::new(Cell::new(false)),
            tracker: Rc::new(RefCell::new(TriggerTracker::default())),
        };
        let reactive = session.clone();
        effect(move || {
            if reactive.stopped.get() {
                return;
            }
            let status = reactive.proxy.status();
            let _ = reactive.proxy.event_revision();
            untracked(|| reactive.evaluate_pending(status.writable()));
        });
        let quitting = session.clone();
        on_app_quit(move || {
            quitting.shutdown();
            async {}
        });
        let cleanup_session = session.clone();
        cleanup(move || {
            cleanup_session.shutdown();
        });
        session
    }

    /// Returns whether the global automatic wear master switch is currently enabled.
    pub(crate) fn is_enabled(&self) -> bool {
        self.state.with(|state| state.enabled)
    }

    /// Returns whether the game proxy can apply automatic wear right now.
    pub(crate) fn is_available(&self) -> bool {
        self.proxy.status().writable()
    }

    /// Returns whether the first-time risk confirmation modal is open.
    pub(crate) fn is_confirming(&self) -> bool {
        self.confirming.get()
    }

    /// Returns the latest automatic wear summary, if one has been recorded.
    pub(crate) fn last_summary(&self) -> Option<AutoWearSummary> {
        self.state.with(|state| state.last_summary.clone())
    }

    /// Returns the latest user-facing error or offline notice, if any.
    pub(crate) fn error(&self) -> Option<String> {
        self.error.get()
    }

    /// Returns the shared revision signal bumped after preset automation or auto wear updates.
    pub(crate) fn presets_revision(&self) -> Signal<u64> {
        self.presets_revision
    }

    /// Handles one click on the home global automatic wear switch.
    pub(crate) fn toggle_global(&self) {
        let current = self.state.get_untracked();
        if current.enabled {
            self.confirming.set(false);
            if self.persist_global(AutoWear {
                enabled: false,
                risk_confirmed: current.risk_confirmed,
            }) {
                self.tracker.borrow_mut().invalidate_evaluation();
            }
            return;
        }
        if !self.proxy.status().writable() {
            self.error.set(Some(
                "游戏内代理离线或版本不匹配，无法开启全局自动穿戴。".into(),
            ));
            return;
        }
        self.error.set(None);
        if !current.risk_confirmed {
            self.confirming.set(true);
            return;
        }
        self.persist_global(AutoWear {
            enabled: true,
            risk_confirmed: true,
        });
    }

    /// Confirms the independent automatic wear risk dialog and enables the global switch.
    pub(crate) fn confirm_risk(&self) {
        self.confirming.set(false);
        if !self.proxy.status().writable() {
            self.error.set(Some(
                "游戏内代理离线或版本不匹配，无法开启全局自动穿戴。".into(),
            ));
            return;
        }
        self.persist_global(AutoWear {
            enabled: true,
            risk_confirmed: true,
        });
    }

    /// Dismisses the independent risk dialog without enabling automatic wear.
    pub(crate) fn cancel_risk(&self) {
        if self.confirming.get_untracked() {
            self.confirming.set(false);
        }
    }

    /// Clears deduplication state after a per-preset automation change and refreshes cards.
    pub(crate) fn notify_preset_automation_changed(&self) {
        self.tracker.borrow_mut().invalidate_evaluation();
        self.presets_revision.update(|revision| *revision += 1);
    }

    /// Stops automatic wear permanently and disconnects the agent pipe.
    pub(crate) fn shutdown(&self) {
        if self.stopped.replace(true) {
            return;
        }
        self.tracker.borrow_mut().stop();
        self.proxy.disconnect();
    }

    fn persist_global(&self, settings: AutoWear) -> bool {
        let Some(db) = self.db.as_ref() else {
            self.error.set(Some("当前环境不可保存自动穿戴开关".into()));
            return false;
        };
        match save_global_auto_wear(db, settings) {
            Ok(()) => {
                self.state.update(|state| {
                    state.enabled = settings.enabled;
                    state.risk_confirmed = settings.risk_confirmed;
                });
                self.error.set(None);
                true
            }
            Err(error) => {
                self.error.set(Some(error));
                false
            }
        }
    }

    fn evaluate_pending(&self, writable: bool) {
        let events = self.proxy.drain_events();
        let snapshot_uid = if writable {
            self.proxy.active_uid()
        } else {
            None
        };
        let snapshot_scene = if writable {
            self.proxy.scene_id()
        } else {
            None
        };
        let snapshot_team = if writable {
            self.proxy.team()
        } else {
            Vec::new()
        };
        let global_enabled = self.state.with_untracked(|state| state.enabled);
        let signature = self.tracker.borrow_mut().observe(
            writable,
            global_enabled,
            snapshot_uid,
            snapshot_scene,
            snapshot_team,
            &events,
        );
        let Some(signature) = signature else {
            return;
        };
        let Some(db) = self.db.as_ref() else {
            return;
        };
        match execute_trigger(db, &self.proxy, self.encyclopedia.as_ref(), &signature) {
            Ok(Some(summary)) => {
                self.state.update(|state| {
                    state.last_summary = Some(summary);
                });
                self.error.set(None);
                self.presets_revision.update(|revision| *revision += 1);
            }
            Ok(None) => {}
            Err(error) => {
                self.error.set(Some(format!("自动穿戴执行失败：{error}")));
            }
        }
    }
}
