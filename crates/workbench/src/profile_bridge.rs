//! Strongly typed native service bridge for the TSX owned-character page.
//!
//! Reactive publishing and listener lifecycle follow
//! `docs/architecture/reactive-bridge.md` through `reactive_bridge`.
//!
//! Roster/detail/preset read projections live behind the shared
//! `RoleSnapshotCache` and revision keys described in
//! `docs/architecture/profile-domain.md`. Planner and growth actions are
//! independent domain bridges (`NativePlanner`, `NativeGrowth`) that publish
//! through the same `ProfileChannel` and `RoleDataRevisions` seam.

use crate::encyclopedia::{Data, Encyclopedia};
use crate::error_text::{Notice, danger, local_db};
use crate::game_proxy::{GameProxyAccess, GameProxyStatus};
use crate::inventory::{ArtifactSnapshotEntry, stat_label};
use crate::local_db::LocalDb;
use crate::presets::{
    self, Automation, Preset, PresetDraft, PresetSlotBinding, Slot,
    auto_wear::{self, AutoWearSession},
};
use crate::profile::Profile;
use crate::profile::cache::{CountsKey, DetailKey, PlannerKey, RoleSnapshotCache, RosterCardsKey};
use crate::profile::projection::{
    ability_icon_ref, artifact_name, artifacts_json, character_rarity, data_skill_depot,
    delete_dialog_json, describe, display_name, editor_json, equipped_snapshot, filtered_artifacts,
    growth_item_key, identity, notice_json, preset_card_json, roster_card_json, static_stats_json,
    status_json, weapon_json, weapon_type_label, wear_guid,
};
use crate::profile::view::{
    DetailView, EditorState, PickerState, PresetCtx, RefreshedEquipment, Target, WearState,
};
use crate::reactive_bridge::{self, ReactiveChannel};
use crate::role_data::{DataRevision, RoleDataChanges, RoleDataRevisions, RoleDataStamp};
use crate::roster::{self, Character};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

struct Shared {
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    load_error: Option<String>,
    revisions: RoleDataRevisions,
    encyclopedia: Option<Encyclopedia>,
    game_proxy: GameProxyAccess,
    auto_wear: AutoWearSession,
    #[cfg(feature = "fixture")]
    observers: crate::bridge_observers::BridgeObservers,
    snapshot_cache: Rc<RoleSnapshotCache>,
    cached_snapshot: RefCell<Option<Value>>,
    ui_revision: Cell<u64>,
    planner_state_revision: Cell<u64>,
    uid_initialized: RefCell<bool>,
    uid_seen: RefCell<Option<String>>,
    selected: RefCell<Option<String>>,
    editor: RefCell<Option<EditorState>>,
    name: RefCell<String>,
    confirm_delete: RefCell<Option<i64>>,
    error: RefCell<Option<Notice>>,
    notice: RefCell<Option<Notice>>,
    wear: RefCell<Option<WearState>>,
    refreshed: RefCell<Option<RefreshedEquipment>>,
    auto_config: RefCell<Option<i64>>,
    planner: RefCell<crate::planner::PlannerUiState>,
}

#[derive(Clone)]
pub(crate) struct ProfileBridge(Rc<Shared>);

pub(crate) struct ProfileChannel;

impl ReactiveChannel for ProfileChannel {
    type Bridge = ProfileBridge;
    type Snapshot = Value;
}

impl ProfileBridge {
    /// Creates the per-shell profile bridge over the shared workbench services.
    pub(crate) fn new(
        db: Result<LocalDb, String>,
        profile: Signal<Profile>,
        load_error: Option<String>,
        revisions: RoleDataRevisions,
        encyclopedia: Option<Encyclopedia>,
        game_proxy: GameProxyAccess,
        auto_wear: AutoWearSession,
    ) -> Self {
        Self(Rc::new(Shared {
            db,
            profile,
            load_error,
            revisions,
            encyclopedia,
            game_proxy,
            auto_wear,
            #[cfg(feature = "fixture")]
            observers: crate::bridge_observers::BridgeObservers::default(),
            snapshot_cache: Rc::new(RoleSnapshotCache::default()),
            cached_snapshot: RefCell::new(None),
            ui_revision: Cell::new(0),
            planner_state_revision: Cell::new(0),
            uid_initialized: RefCell::new(false),
            uid_seen: RefCell::new(None),
            selected: RefCell::new(None),
            editor: RefCell::new(None),
            name: RefCell::new(String::new()),
            confirm_delete: RefCell::new(None),
            error: RefCell::new(None),
            notice: RefCell::new(None),
            wear: RefCell::new(None),
            refreshed: RefCell::new(None),
            auto_config: RefCell::new(None),
            planner: RefCell::new(crate::planner::PlannerUiState::default()),
        }))
    }

    /// Installs this bridge into the ambient native module slot.
    pub(crate) fn install(&self) {
        reactive_bridge::install::<ProfileChannel>(self.clone());
    }

    /// Attaches fixture-only observation callbacks before installation.
    #[cfg(feature = "fixture")]
    pub(crate) fn with_observers(
        mut self,
        observers: crate::bridge_observers::BridgeObservers,
    ) -> Self {
        if let Some(shared) = Rc::get_mut(&mut self.0) {
            shared.observers = observers;
        }
        self
    }

    /// Returns the fixture-only observation callbacks.
    #[cfg(feature = "fixture")]
    pub(crate) fn observers(&self) -> &crate::bridge_observers::BridgeObservers {
        &self.0.observers
    }

    /// Returns the currently installed profile bridge, if any.
    pub(crate) fn current() -> Option<Self> {
        reactive_bridge::current_bridge::<ProfileChannel>()
    }

    /// Recomputes and caches the first snapshot while the native reactive context is active.
    #[cfg(test)]
    pub(crate) fn prime_cache(&self) {
        self.sync_data_revision();
        *self.0.cached_snapshot.borrow_mut() = Some(self.compute_snapshot());
    }

    #[cfg(test)]
    fn cached_snapshot(&self) -> Option<Value> {
        self.0.cached_snapshot.borrow().clone()
    }

    fn touch_ui(&self) {
        self.0
            .ui_revision
            .set(self.0.ui_revision.get().wrapping_add(1));
    }

    fn data_revision(&self) -> DataRevision {
        self.0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| {
                encyclopedia
                    .data()
                    .ok()
                    .map(|_| DataRevision::Pack(encyclopedia.revision()))
            })
            .unwrap_or(DataRevision::Unavailable)
    }

    fn sync_data_revision(&self) -> DataRevision {
        let revision = self.data_revision();
        self.0.revisions.sync_data(revision);
        revision
    }

    /// Observes the encyclopedia pack revision before domain reads without
    /// touching reactive signals, so TSX effect getters stay runtime-free.
    pub(crate) fn refresh_data_revision(&self) {
        let revision = self.data_revision();
        self.0.revisions.observe_data_revision(revision);
    }

    fn sync_uid(&self, uid: Option<String>) {
        let initialized = *self.0.uid_initialized.borrow();
        let changed = !initialized || *self.0.uid_seen.borrow() != uid;
        if changed {
            *self.0.uid_initialized.borrow_mut() = true;
            *self.0.uid_seen.borrow_mut() = uid;
            self.reset_transient();
        }
    }

    fn invalidate_planner(&self) {
        self.0.revisions.notify(RoleDataChanges::planner_only());
    }

    fn reset_transient(&self) {
        *self.0.selected.borrow_mut() = None;
        *self.0.editor.borrow_mut() = None;
        self.0.name.borrow_mut().clear();
        *self.0.confirm_delete.borrow_mut() = None;
        *self.0.error.borrow_mut() = None;
        *self.0.notice.borrow_mut() = None;
        *self.0.wear.borrow_mut() = None;
        *self.0.refreshed.borrow_mut() = None;
        *self.0.auto_config.borrow_mut() = None;
        self.with_planner(crate::planner::PlannerUiState::clear);
        self.touch_ui();
    }

    fn current_target(&self) -> Option<Target> {
        let selected = self.0.selected.borrow().clone()?;
        self.target_for_identity(&selected)
    }

    fn target_for_identity(&self, selected: &str) -> Option<Target> {
        let uid = self.0.profile.get_untracked().active_uid?;
        let db = self.0.db.as_ref().ok()?.clone();
        let roster_revision = self.0.revisions.roster.get_untracked();
        let roster = self
            .roster_source_cached(&db, &uid, roster_revision)
            .ok()??;
        let character = roster
            .characters
            .iter()
            .find(|character| identity(character) == selected)?
            .clone();
        Some(Target {
            db,
            uid,
            identity: selected.to_owned(),
            character,
            roster: roster.characters.clone(),
        })
    }

    fn roster_source_cached(
        &self,
        db: &LocalDb,
        uid: &str,
        roster_revision: u64,
    ) -> Result<Option<Rc<roster::Roster>>, String> {
        self.0
            .snapshot_cache
            .roster_source(db, uid, roster_revision)
    }

    fn equipment_or_error(
        &self,
        db: &LocalDb,
        uid: &str,
        inventory_revision: u64,
    ) -> Rc<crate::inventory::EquipmentProjection> {
        match self.0.snapshot_cache.equipment(db, uid, inventory_revision) {
            Ok(projection) => projection,
            Err(error) => Rc::new(crate::inventory::EquipmentProjection {
                weapons: Err(error.clone()),
                artifacts: Err(error),
            }),
        }
    }

    fn snapshot(&self) -> Value {
        self.sync_data_revision();
        let snapshot = self.compute_snapshot();
        *self.0.cached_snapshot.borrow_mut() = Some(snapshot.clone());
        snapshot
    }

    fn compute_snapshot(&self) -> Value {
        #[cfg(feature = "fixture")]
        self.0.observers.profile_snapshot();
        let profile = self.0.profile.get();
        let stamp = self.0.revisions.tracked_stamp();
        let proxy_status = self.0.game_proxy.status();
        let _ = self.0.game_proxy.event_revision();
        let role_data = json!({
            "roster": stamp.roster,
            "growth": stamp.growth,
            "inventory": stamp.inventory,
        });
        let uid = profile.active_uid.clone();
        self.sync_uid(uid.clone());
        let load_error = self.0.load_error.clone();
        let data_arc = self
            .0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let data = data_arc.as_deref();
        let roster = self.roster_json_cached(uid.as_deref(), data, stamp);
        let mut detail = Value::Null;
        if let Some(uid_value) = uid.as_deref()
            && let Some(selected) = self.0.selected.borrow().clone()
            && let Ok(db) = self.0.db.as_ref()
            && let Ok(Some(roster)) = self.roster_source_cached(db, uid_value, stamp.roster)
            && let Some(character) = roster
                .characters
                .iter()
                .find(|character| identity(character) == selected)
        {
            detail = self.detail_json_cached(
                db,
                uid_value,
                &selected,
                character,
                &roster.characters,
                roster.source_ms,
                data,
                &proxy_status,
                stamp,
            );
        }
        let planner = self.planner_json_cached(uid.as_deref(), data, stamp);
        let writable = proxy_status.writable();
        let proxy = json!({
            "writable": writable,
            "label": proxy_status.label(),
            "detail": proxy_status.detail(),
            "readOnlyHint": proxy_status.read_only_hint(),
        });
        let counts = self.counts_json_cached(uid.as_deref(), stamp);
        json!({
            "loadError": load_error,
            "activeUid": uid,
            "proxy": proxy,
            "roleData": role_data,
            "counts": counts,
            "roster": roster,
            "detail": detail,
            "planner": planner,
        })
    }

    fn counts_json_cached(&self, uid: Option<&str>, stamp: RoleDataStamp) -> Value {
        let Some(uid_value) = uid else {
            return json!({ "growth": 0, "presets": 0 });
        };
        let key = CountsKey {
            uid: uid_value.to_owned(),
            growth_revision: stamp.growth,
            presets_revision: stamp.presets,
        };
        let empty = json!({ "growth": 0, "presets": 0 });
        self.0
            .snapshot_cache
            .counts(key, || match self.0.db.as_ref() {
                Ok(db) => db.load_profile_counts(uid_value).map_or_else(
                    |_| empty.clone(),
                    |counts| json!({ "growth": counts.growth, "presets": counts.presets }),
                ),
                Err(_) => empty,
            })
    }

    fn planner_json_cached(
        &self,
        uid: Option<&str>,
        data: Option<&Data>,
        stamp: RoleDataStamp,
    ) -> Value {
        let key = PlannerKey {
            uid: uid.map(str::to_owned),
            roster_revision: stamp.roster,
            inventory_revision: stamp.inventory,
            planner_revision: stamp.planner,
            data: stamp.data,
            state_revision: self.0.planner_state_revision.get(),
        };
        self.0.snapshot_cache.planner(key, || {
            let cached_roster = match (uid, self.0.db.as_ref().ok()) {
                (Some(uid_value), Some(db_value)) => self
                    .roster_source_cached(db_value, uid_value, stamp.roster)
                    .ok()
                    .flatten(),
                _ => None,
            };
            let characters = cached_roster
                .as_ref()
                .map_or(&[][..], |roster| roster.characters.as_slice());
            #[cfg(feature = "fixture")]
            self.0.observers.profile_planner();
            crate::planner::snapshot_json_with_roster(
                self.0.db.as_ref(),
                uid,
                data,
                &self.0.planner.borrow(),
                characters,
            )
        })
    }

    fn roster_json_cached(
        &self,
        uid: Option<&str>,
        data: Option<&Data>,
        stamp: RoleDataStamp,
    ) -> Value {
        let Some(uid_value) = uid else {
            return json!({ "state": "noUid", "cards": [] });
        };
        let db = match self.0.db.as_ref() {
            Ok(db) => db,
            Err(error) => {
                return json!({
                    "state": "error",
                    "error": danger(error).message().to_owned(),
                    "cards": [],
                });
            }
        };
        let key = RosterCardsKey {
            uid: uid_value.to_owned(),
            roster_revision: stamp.roster,
            inventory_revision: stamp.inventory,
            data: stamp.data,
        };
        let (source_ms, mut value) = self.0.snapshot_cache.roster_cards(key, || {
            let roster_result = self.roster_source_cached(db, uid_value, stamp.roster);
            match roster_result {
                Ok(Some(roster)) if !roster.characters.is_empty() => {
                    let equipment = self.equipment_or_error(db, uid_value, stamp.inventory);
                    let cards = roster
                        .characters
                        .iter()
                        .map(|character| {
                            #[cfg(feature = "fixture")]
                            self.0.observers.profile_roster_card();
                            roster_card_json(character, data, &equipment)
                        })
                        .collect::<Vec<_>>();
                    (
                        Some(roster.source_ms),
                        json!({
                            "state": "list",
                            "cards": cards,
                        }),
                    )
                }
                Ok(_) => (None, json!({ "state": "empty", "cards": [] })),
                Err(error) => (
                    None,
                    json!({
                        "state": "error",
                        "error": danger(error.as_str()).message().to_owned(),
                        "cards": [],
                    }),
                ),
            }
        });
        if let Some(source_ms) = source_ms
            && let Some(object) = value.as_object_mut()
        {
            object.insert("status".into(), status_json(source_ms));
        }
        value
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one cached character detail entry keeps roster, data, proxy status and revision key together"
    )]
    fn detail_json_cached(
        &self,
        db: &LocalDb,
        uid: &str,
        identity: &str,
        character: &Character,
        roster: &[Character],
        source_ms: i64,
        data: Option<&Data>,
        status: &GameProxyStatus,
        stamp: RoleDataStamp,
    ) -> Value {
        let key = DetailKey {
            uid: uid.to_owned(),
            identity: identity.to_owned(),
            roster_revision: stamp.roster,
            inventory_revision: stamp.inventory,
            presets_revision: stamp.presets,
            data: stamp.data,
            ui_revision: self.0.ui_revision.get(),
            proxy_status: status.clone(),
            proxy_event_revision: self.0.game_proxy.event_revision(),
        };
        let (cached_source_ms, mut value) = self.0.snapshot_cache.detail(key, || {
            #[cfg(feature = "fixture")]
            self.0.observers.profile_detail();
            let equipment = self.equipment_or_error(db, uid, stamp.inventory);
            let view = DetailView {
                db,
                uid,
                character,
                roster,
                source_ms,
                data,
                equipment: &equipment,
            };
            (Some(source_ms), self.detail_json(&view, status))
        });
        if let Some(source_ms) = cached_source_ms
            && let Some(object) = value.as_object_mut()
        {
            object.insert("status".into(), status_json(source_ms));
        }
        value
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one character detail projection keeps weapon, talents, artifacts and constellations together"
    )]
    fn detail_json(&self, view: &DetailView<'_>, status: &GameProxyStatus) -> Value {
        let description = describe(view.character, view.data);
        let identity = identity(view.character);
        let library_link = description
            .entry
            .filter(|_| view.data.is_some())
            .map(|entry| {
                let name = description.name.clone();
                json!({
                    "category": entry.category().key(),
                    "slug": view.data.map_or_else(String::new, |data| data.slug(entry)),
                    "name": name,
                    "label": "资料库",
                    "testId": "profile-character-detail-library-link",
                })
            });
        let (artifacts, artifact_entries) = {
            let refreshed = self.0.refreshed.borrow();
            let (captured_at, entries, artifact_error) = equipped_snapshot(view);
            (
                artifacts_json(
                    view,
                    refreshed.as_ref(),
                    captured_at,
                    entries,
                    artifact_error,
                ),
                entries,
            )
        };
        let gacha_icon = json!({
            "kind": "gacha",
            "key": view.character.key,
            "configId": view.character.config_id,
            "rarity": character_rarity(view.data, &view.character.key),
        });
        let element_key = view.character.element.as_deref().unwrap_or("none");
        let character_rarity_value = character_rarity(view.data, &view.character.key).unwrap_or(4);
        let data_character = description
            .entry
            .zip(view.data)
            .and_then(|(entry, data)| data.character(entry));
        let depot =
            data_character.and_then(|row| data_skill_depot(row, view.character.element.as_deref()));
        let weapon = weapon_json(view);
        let combat: Vec<Value> = [
            ("normalAttack", "普通攻击", view.character.talent.auto),
            ("elementalSkill", "元素战技", view.character.talent.skill),
            ("elementalBurst", "元素爆发", view.character.talent.burst),
        ]
        .into_iter()
        .map(|(slot, label, level)| {
            let name = depot.map_or_else(
                || label.to_owned(),
                |depot| match slot {
                    "normalAttack" => depot.normal_attack.name.clone(),
                    "elementalSkill" => depot.elemental_skill.name.clone(),
                    _ => depot.elemental_burst.name.clone(),
                },
            );
            json!({
                "slot": slot,
                "label": label,
                "name": name,
                "level": level,
                "testId": format!("profile-character-detail-talent-{slot}"),
                "icon": ability_icon_ref(
                    "skill",
                    view.character,
                    slot,
                    None,
                    character_rarity_value,
                ),
            })
        })
        .collect();
        let passives: Vec<Value> = depot.map_or_else(Vec::new, |depot| {
            depot
                .passives
                .iter()
                .enumerate()
                .map(|(index, passive)| {
                    json!({
                        "index": index,
                        "name": passive.name,
                        "testId": format!("profile-character-detail-passive-{index}"),
                        "icon": ability_icon_ref(
                            "passive",
                            view.character,
                            "",
                            Some(index),
                            character_rarity_value,
                        ),
                    })
                })
                .collect()
        });
        let constellations: Vec<Value> = (1..=6)
            .map(|level| {
                let row = depot
                    .and_then(|depot| depot.constellations.iter().find(|row| row.level == level));
                json!({
                    "level": level,
                    "name": row.map_or_else(|| format!("命之座 {level}"), |row| row.name.clone()),
                    "description": row.map_or_else(String::new, |row| row.description.clone()),
                    "unlocked": level <= view.character.constellation,
                    "testId": format!("profile-character-detail-constellation-{level}"),
                    "icon": ability_icon_ref(
                        "constellation",
                        view.character,
                        "",
                        Some(usize::from(level)),
                        character_rarity_value,
                    ),
                })
            })
            .collect();
        let growth_key = growth_item_key(view.character, view.data);
        json!({
            "identity": identity,
            "uid": view.uid,
            "name": description.name,
            "title": format!("角色详情：{}", description.name),
            "muted": format!("UID {} · 已拥有角色快照", view.uid),
            "elementKey": element_key,
            "elementLabel": description.element,
            "rarity": character_rarity_value,
            "level": view.character.level,
            "ascension": view.character.ascension,
            "constellationLevel": view.character.constellation,
            "weaponTypeKey": data_character.map(|row| row.weapon_type.as_key()),
            "weaponTypeLabel": data_character
                .map_or_else(|| "未知".to_owned(), |row| weapon_type_label(row.weapon_type.as_key())),
            "growthKey": growth_key,
            "elementLine": format!("元素：{} · 稀有度：{}", description.element, description.rarity),
            "levelLine": format!("等级 {} · 突破 {}", view.character.level, view.character.ascension),
            "constellationLine": format!("命座 {}", view.character.constellation),
            "talentsLine": format!(
                "天赋 {}/{}/{}",
                view.character.talent.auto, view.character.talent.skill, view.character.talent.burst
            ),
            "status": status_json(view.source_ms),
            "icon": {
                "kind": "character",
                "key": view.character.key,
                "configId": view.character.config_id,
                "rarity": character_rarity(view.data, &view.character.key),
            },
            "gachaIcon": gacha_icon,
            "libraryLink": library_link,
            "proxy": {
                "statusLine": format!("状态：{}", status.label()),
                "detailLine": status.detail(),
                "readOnlyHint": status.read_only_hint(),
            },
            "weapon": weapon,
            "talents": {
                "combat": combat,
                "passives": passives,
                "planLabel": "规划天赋养成",
            },
            "constellations": constellations,
            "stats": static_stats_json(view, artifact_entries),
            "artifacts": artifacts,
            "presets": self.presets_json(view, status),
        })
    }

    fn presets_json(&self, view: &DetailView<'_>, status: &GameProxyStatus) -> Value {
        let writable = status.writable();
        let current_scene_id = self.0.game_proxy.scene_id();
        let agent_artifacts = if writable {
            self.0.game_proxy.artifacts().ok()
        } else {
            None
        };
        let (warehouse, warehouse_error): (&[ArtifactSnapshotEntry], Option<Notice>) =
            match &view.equipment.artifacts {
                Ok(Some(projection)) => (projection.warehouse.as_slice(), None),
                Ok(None) => (&[], None),
                Err(error) => {
                    log::warn!("读取圣遗物仓库失败：{error}");
                    (
                        &[],
                        Some(danger(format!("无法读取圣遗物仓库：{}", local_db(error)))),
                    )
                }
            };
        let mut presets = json!({
            "writable": writable,
            "warehouseError": warehouse_error.as_ref().map(notice_json),
            "readonlyText": if writable { Value::Null } else { json!("代理离线或版本不匹配，当前只读。") },
            "createLabel": "新建预设",
            "disabledLabel": "新建圣遗物预设（代理未连接，只读）",
            "error": self.0.error.borrow().as_ref().map(notice_json),
            "notice": self.0.notice.borrow().as_ref().map(notice_json),
            "emptyTitle": "暂无圣遗物预设",
            "emptyDescription": "",
            "cards": [],
            "editor": null,
            "confirmDelete": null,
            "listError": null,
        });
        let Some(object) = presets.as_object_mut() else {
            return presets;
        };
        let editor_state = self.0.editor.borrow().clone();
        let wear_state = self.0.wear.borrow().clone();
        let auto_config = *self.0.auto_config.borrow();
        match presets::list_presets(view.db, view.uid) {
            Ok(stored) => {
                let ctx = PresetCtx {
                    view,
                    warehouse,
                    status,
                    current_scene_id,
                    agent_artifacts: agent_artifacts.as_deref(),
                    auto_wear: &self.0.auto_wear,
                    game_proxy: &self.0.game_proxy,
                };
                let cards = stored
                    .iter()
                    .enumerate()
                    .map(|(index, preset)| {
                        preset_card_json(
                            index,
                            preset,
                            &ctx,
                            writable,
                            auto_config == Some(preset.id),
                            wear_state
                                .as_ref()
                                .filter(|wear| wear.preset_id == preset.id),
                        )
                    })
                    .collect::<Vec<_>>();
                let empty = stored.is_empty() && editor_state.is_none();
                object.insert("cards".into(), json!(cards));
                object.insert("empty".into(), json!(empty));
                if let Some(id) = *self.0.confirm_delete.borrow()
                    && let Some(preset) = stored.iter().find(|preset| preset.id == id)
                {
                    object.insert("confirmDelete".into(), delete_dialog_json(view, preset));
                }
            }
            Err(error) => {
                object.insert(
                    "listError".into(),
                    json!(danger(format!("无法读取圣遗物预设：{}", local_db(&error))).message()),
                );
            }
        }
        if let Some(state) = editor_state.as_ref() {
            let name = self.0.name.borrow();
            object.insert(
                "editor".into(),
                editor_json(view, warehouse, state, &name, agent_artifacts.as_deref()),
            );
        }
        presets
    }

    fn save_automation(
        &self,
        db: &LocalDb,
        uid: &str,
        preset_id: i64,
        automation: &Automation,
    ) -> bool {
        match presets::save_automation(db, uid, preset_id, automation) {
            Ok(()) => {
                *self.0.error.borrow_mut() = None;
                self.0.auto_wear.notify_preset_automation_changed();
                true
            }
            Err(error) => {
                *self.0.error.borrow_mut() = Some(danger(format!(
                    "无法保存自动穿戴配置：{}",
                    local_db(&error)
                )));
                false
            }
        }
    }

    /// Narrow accessors used by the independent planner and growth domain bridges.
    pub(crate) fn database(&self) -> Result<LocalDb, String> {
        self.0.db.clone()
    }

    pub(crate) fn active_uid(&self) -> Option<String> {
        self.0.profile.get_untracked().active_uid
    }

    pub(crate) fn revisions(&self) -> RoleDataRevisions {
        self.0.revisions
    }

    pub(crate) fn auto_wear_session(&self) -> AutoWearSession {
        self.0.auto_wear.clone()
    }

    pub(crate) fn encyclopedia_data(&self) -> Option<std::sync::Arc<Data>> {
        self.0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok())
    }

    pub(crate) fn snapshot_cache(&self) -> Rc<RoleSnapshotCache> {
        Rc::clone(&self.0.snapshot_cache)
    }

    pub(crate) fn with_planner<T>(
        &self,
        change: impl FnOnce(&mut crate::planner::PlannerUiState) -> T,
    ) -> T {
        let result = change(&mut self.0.planner.borrow_mut());
        self.0
            .planner_state_revision
            .set(self.0.planner_state_revision.get().wrapping_add(1));
        result
    }

    pub(crate) fn invalidate_planner_revision(&self) {
        self.invalidate_planner();
    }

    pub(crate) fn snapshot_value(&self) -> Value {
        self.snapshot()
    }
}

impl ProfileBridge {
    fn open_create(&self, character_guid: &str, character_key: &str) {
        self.touch_ui();
        self.0.name.borrow_mut().clear();
        *self.0.error.borrow_mut() = None;
        *self.0.confirm_delete.borrow_mut() = None;
        *self.0.editor.borrow_mut() = Some(EditorState {
            preset_id: None,
            character_guid: character_guid.to_owned(),
            character_key: character_key.to_owned(),
            active_slot: Slot::Flower,
            slots: BTreeMap::new(),
            picker: Some(PickerState {
                slot: Slot::Flower,
                set_key: None,
                descending: true,
            }),
        });
    }

    fn open_edit(&self, preset: &Preset, owner_key: &str) {
        self.touch_ui();
        self.0.name.borrow_mut().clone_from(&preset.name);
        *self.0.error.borrow_mut() = None;
        *self.0.confirm_delete.borrow_mut() = None;
        *self.0.editor.borrow_mut() = Some(EditorState {
            preset_id: Some(preset.id),
            character_guid: preset.character_guid.clone(),
            character_key: owner_key.to_owned(),
            active_slot: Slot::Flower,
            slots: preset
                .slots
                .iter()
                .map(|binding| (binding.slot, binding.clone()))
                .collect(),
            picker: Some(PickerState {
                slot: Slot::Flower,
                set_key: None,
                descending: true,
            }),
        });
    }

    fn close_editor(&self) {
        self.touch_ui();
        *self.0.editor.borrow_mut() = None;
        self.0.name.borrow_mut().clear();
        *self.0.error.borrow_mut() = None;
        *self.0.confirm_delete.borrow_mut() = None;
        *self.0.wear.borrow_mut() = None;
    }

    fn update_editor(&self, change: impl FnOnce(&mut EditorState)) {
        self.touch_ui();
        let mut editor = self.0.editor.borrow_mut();
        if let Some(state) = editor.as_mut() {
            change(state);
        }
    }

    fn editor_clone(&self) -> Option<EditorState> {
        self.0.editor.borrow().clone()
    }

    fn execute_wear(
        &self,
        target: &Target,
        preset_id: i64,
        target_guid: &str,
    ) -> Result<(), String> {
        let preset = presets::read_preset(&target.db, &target.uid, preset_id)?
            .ok_or_else(|| "圣遗物预设不存在".to_owned())?;
        let target_character = target
            .roster
            .iter()
            .find(|character| identity(character) == target_guid)
            .ok_or_else(|| "游戏角色不属于当前 UID".to_owned())?;
        let target_numeric =
            wear_guid(target_character).ok_or_else(|| "游戏角色缺少游戏内实例编号".to_owned())?;
        let status = self.0.game_proxy.status();
        if !status.writable() {
            return Err(status
                .read_only_hint()
                .unwrap_or("游戏内代理不可用")
                .to_owned());
        }
        let active_uid = self
            .0
            .game_proxy
            .active_uid()
            .ok_or_else(|| "代理未上报已验证的实际登录 UID".to_owned())?;
        if active_uid != target.uid {
            return Err(format!(
                "实际登录 UID {active_uid} 与当前浏览 UID {} 不一致",
                target.uid
            ));
        }
        let artifacts = self.0.game_proxy.artifacts().map_err(|error| {
            log::warn!("读取代理圣遗物仓库失败：{error}");
            "无法读取代理圣遗物仓库，请稍后重试。".to_owned()
        })?;
        let resolution = presets::resolve_wear(target_numeric, &preset.slots, &artifacts);
        let report = match resolution.command() {
            Some(command) => self.0.game_proxy.wear(command),
            None => Ok(crate::game_proxy::WearReport { slots: Vec::new() }),
        };
        let (outcome, slots) = presets::finish_wear(&resolution, &report);
        let data_arc = self
            .0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let data = data_arc.as_deref();
        let names = target
            .roster
            .iter()
            .filter_map(|character| {
                wear_guid(character).map(|guid| (guid, display_name(character, data)))
            })
            .collect::<Vec<_>>();
        let affected_characters = resolution
            .affected_guids
            .iter()
            .map(|guid| {
                names
                    .iter()
                    .find(|(candidate, _)| candidate == guid)
                    .map_or_else(|| "未识别的角色".to_owned(), |(_, name)| name.clone())
            })
            .collect();
        presets::save_result(
            &target.db,
            &target.uid,
            preset_id,
            &presets::WearResult {
                outcome,
                slots,
                affected_characters,
                conflicts: Vec::new(),
                recorded_at: chrono::Utc::now().timestamp(),
            },
        )?;
        match self.0.game_proxy.equipment(target_numeric) {
            Ok(refreshed) => {
                *self.0.refreshed.borrow_mut() = Some(RefreshedEquipment {
                    character_guid: target_guid.to_owned(),
                    slots: refreshed,
                });
                *self.0.notice.borrow_mut() = None;
            }
            Err(error) => {
                log::warn!("穿戴成功后刷新代理圣遗物失败：{error}");
                *self.0.notice.borrow_mut() = Some(Notice::warning(
                    "穿戴已完成，但未能刷新代理圣遗物数据；可稍后重新检查。",
                ));
            }
        }
        Ok(())
    }

    fn preset_preset_id(request: &Value) -> Option<i64> {
        request.get("presetId").and_then(Value::as_i64)
    }
}

fn preset_action_slot(request: &Value) -> Option<Slot> {
    request
        .get("slot")
        .and_then(Value::as_str)
        .and_then(Slot::from_key)
}

fn read_current_preset(target: &Target, preset_id: i64) -> Option<Preset> {
    presets::read_preset(&target.db, &target.uid, preset_id)
        .ok()
        .flatten()
}

fn current_bridge() -> Option<ProfileBridge> {
    ProfileBridge::current()
}

pub(crate) fn current_snapshot() -> Value {
    reactive_bridge::current::<ProfileChannel>(empty_snapshot(), ProfileBridge::snapshot)
}

fn empty_snapshot() -> Value {
    json!({
        "loadError": null,
        "activeUid": null,
        "roleData": { "roster": 0, "growth": 0, "inventory": 0 },
        "counts": { "growth": 0, "presets": 0 },
        "roster": { "state": "noUid", "cards": [] },
        "detail": null,
        "planner": crate::planner::empty_snapshot_json(),
    })
}

pub(crate) fn with_bridge(change: impl FnOnce(&ProfileBridge)) -> Value {
    reactive_bridge::with_bridge::<ProfileChannel>(
        empty_snapshot(),
        |bridge| {
            bridge.refresh_data_revision();
            change(bridge);
            bridge.touch_ui();
        },
        ProfileBridge::snapshot,
    )
}

/// Installs the effect that forwards external profile changes to the TSX listener.
pub(crate) fn mount_notifications() {
    reactive_bridge::mount_notifications::<ProfileChannel>(ProfileBridge::snapshot);
}

/// Native owned-character roster and growth-plan service.
#[module]
pub struct NativeProfile;

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module actions receive request arguments by value from TSX"
)]
impl NativeProfile {
    /// Subscribes to profile changes and returns the subscription token with the current snapshot.
    pub(crate) fn subscribe(listener: Callback<Value>, _cx: &mut ModuleCx) -> Value {
        let (token, snapshot) = reactive_bridge::subscribe::<ProfileChannel>(
            listener,
            empty_snapshot(),
            ProfileBridge::snapshot,
        );
        json!({
            "token": token,
            "snapshot": snapshot,
        })
    }

    /// Releases the listener registered under `token`.
    pub(crate) fn unsubscribe(token: u32, _cx: &mut ModuleCx) {
        reactive_bridge::unsubscribe::<ProfileChannel>(token);
    }

    /// Selects one roster character and opens its detail view.
    pub(crate) fn select_character(identity: String, _cx: &mut ModuleCx) -> Value {
        #[cfg(feature = "fixture")]
        let (started, bridge) = (std::time::Instant::now(), ProfileBridge::current());
        #[cfg(feature = "fixture")]
        if let Some(bridge) = &bridge {
            bridge.observers().profile_select_request();
        }
        let snapshot = with_bridge(|bridge| {
            *bridge.0.selected.borrow_mut() = Some(identity);
        });
        #[cfg(feature = "fixture")]
        if let Some(bridge) = &bridge {
            let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            bridge.observers().profile_select_duration(elapsed);
        }
        snapshot
    }

    /// Returns from character detail to the roster list.
    pub(crate) fn back_to_roster(_cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            *bridge.0.selected.borrow_mut() = None;
        })
    }

    /// Opens a blank preset editor for the selected character.
    pub(crate) fn preset_create(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let explicit = request.get("identity").and_then(Value::as_str);
            let target = explicit
                .and_then(|identity| bridge.target_for_identity(identity))
                .or_else(|| bridge.current_target());
            if let Some(target) = target {
                bridge.open_create(&target.identity, &target.character.key);
            }
        })
    }

    /// Opens the preset editor for one saved preset id.
    pub(crate) fn preset_edit(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(id) = ProfileBridge::preset_preset_id(&request) else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            if let Some(preset) = read_current_preset(&target, id) {
                let owner_key = target
                    .roster
                    .iter()
                    .find(|character| identity(character) == preset.character_guid)
                    .map_or_else(
                        || target.character.key.clone(),
                        |character| character.key.clone(),
                    );
                bridge.open_edit(&preset, &owner_key);
            }
        })
    }

    /// Closes the preset editor and clears transient preset messages.
    pub(crate) fn preset_close_editor(_cx: &mut ModuleCx) -> Value {
        with_bridge(ProfileBridge::close_editor)
    }

    /// Updates the preset editor name draft.
    pub(crate) fn preset_set_name(request: Value) {
        if let Some(bridge) = current_bridge()
            && let Some(name) = request.get("name").and_then(Value::as_str)
        {
            name.clone_into(&mut bridge.0.name.borrow_mut());
            bridge.touch_ui();
        }
    }

    /// Opens a warehouse picker for one editor slot.
    pub(crate) fn preset_slot_warehouse(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(slot) = preset_action_slot(&request) else {
                return;
            };
            *bridge.0.error.borrow_mut() = None;
            bridge.update_editor(|state| {
                state.active_slot = slot;
                state.picker = Some(PickerState {
                    slot,
                    set_key: None,
                    descending: true,
                });
            });
        })
    }

    /// Fills one editor slot from the latest equipped artifact snapshot.
    pub(crate) fn preset_slot_current(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(slot) = preset_action_slot(&request) else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            let Some(editor) = bridge.editor_clone() else {
                return;
            };
            *bridge.0.error.borrow_mut() = None;
            let inventory_revision = bridge.0.revisions.inventory.get_untracked();
            let equipment = bridge.equipment_or_error(&target.db, &target.uid, inventory_revision);
            let character_key = if editor.character_key.is_empty() {
                target.character.key.as_str()
            } else {
                editor.character_key.as_str()
            };
            match &equipment.artifacts {
                Ok(Some(projection)) => {
                    if let Some(artifact) = projection
                        .for_character(character_key)
                        .iter()
                        .find(|artifact| artifact.slot_key == slot.key())
                    {
                        let binding = PresetSlotBinding {
                            slot,
                            instance_guid: artifact.instance_guid.clone(),
                            fingerprint: artifact.instance_guid.clone(),
                            set_key: artifact.set_key.clone(),
                            rarity: artifact.rarity,
                            level: artifact.level,
                            main_stat_key: artifact.main_stat_key.clone(),
                        };
                        bridge.update_editor(|state| {
                            state.slots.insert(slot, binding);
                        });
                    } else {
                        *bridge.0.error.borrow_mut() = Some(Notice::danger(format!(
                            "当前装备没有{}，请从圣遗物仓库选择",
                            slot.label()
                        )));
                    }
                }
                Ok(None) => {
                    *bridge.0.error.borrow_mut() = Some(Notice::danger("暂无可填入的当前装备快照"));
                }
                Err(error) => {
                    *bridge.0.error.borrow_mut() =
                        Some(danger(format!("无法读取当前装备：{}", local_db(error))));
                }
            }
        })
    }

    /// Clears one editor slot to an empty binding.
    pub(crate) fn preset_slot_clear(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(slot) = preset_action_slot(&request) else {
                return;
            };
            bridge.update_editor(|state| {
                state.slots.remove(&slot);
            });
        })
    }

    /// Changes the active set filter of the open warehouse picker.
    pub(crate) fn preset_picker_filter(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let set_key = request
                .get("setKey")
                .and_then(Value::as_str)
                .map(str::to_owned);
            bridge.update_editor(|state| {
                if let Some(picker) = state.picker.as_mut() {
                    picker.set_key = set_key;
                }
            });
        })
    }

    /// Toggles warehouse picker level ordering.
    pub(crate) fn preset_picker_sort(_cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.update_editor(|state| {
                if let Some(picker) = state.picker.as_mut() {
                    picker.descending = !picker.descending;
                }
            });
        })
    }

    /// Selects one warehouse artifact row for the picker's slot.
    pub(crate) fn preset_picker_select(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(index) = request
                .get("index")
                .and_then(Value::as_u64)
                .and_then(|value| usize::try_from(value).ok())
            else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            let inventory_revision = bridge.0.revisions.inventory.get_untracked();
            let equipment = bridge.equipment_or_error(&target.db, &target.uid, inventory_revision);
            let Ok(Some(projection)) = &equipment.artifacts else {
                return;
            };
            let Some(state) = bridge.editor_clone() else {
                return;
            };
            let Some(picker) = state.picker.as_ref() else {
                return;
            };
            let artifacts = filtered_artifacts(&projection.warehouse, picker);
            let Some(artifact) = artifacts.get(index) else {
                return;
            };
            let slot = picker.slot;
            let binding = PresetSlotBinding {
                slot,
                instance_guid: artifact.instance_guid.clone(),
                fingerprint: artifact.instance_guid.clone(),
                set_key: artifact.set_key.clone(),
                rarity: artifact.rarity,
                level: artifact.level,
                main_stat_key: artifact.main_stat_key.clone(),
            };
            bridge.update_editor(|state| {
                state.slots.insert(slot, binding);
                state.picker = None;
            });
        })
    }

    /// Closes the warehouse picker.
    pub(crate) fn preset_picker_close(_cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.update_editor(|state| {
                state.picker = None;
            });
        })
    }

    /// Validates and saves the open preset editor draft.
    pub(crate) fn preset_save(_cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(target) = bridge.current_target() else {
                return;
            };
            let Some(state) = bridge.editor_clone() else {
                return;
            };
            let name = bridge.0.name.borrow().clone();
            let slots: Vec<PresetSlotBinding> = state.slots.values().cloned().collect();
            let result = if let Some(preset_id) = state.preset_id {
                presets::update_preset(&target.db, &target.uid, preset_id, &name, &slots)
            } else {
                let owner = target
                    .roster
                    .iter()
                    .find(|character| identity(character) == state.character_guid)
                    .cloned()
                    .unwrap_or_else(|| target.character.clone());
                let character_guid = if state.character_guid.is_empty() {
                    target.identity.clone()
                } else {
                    state.character_guid.clone()
                };
                presets::save_preset(
                    &target.db,
                    &PresetDraft {
                        uid: target.uid.clone(),
                        character_guid,
                        config_id: owner.config_id.clone().unwrap_or_else(|| owner.key.clone()),
                        character_name: owner.key.clone(),
                        name,
                        slots,
                    },
                )
                .map(|_| ())
            };
            match result {
                Ok(()) => {
                    bridge.0.auto_wear.notify_preset_automation_changed();
                    *bridge.0.editor.borrow_mut() = None;
                    bridge.0.name.borrow_mut().clear();
                    *bridge.0.error.borrow_mut() = None;
                }
                Err(error) => {
                    *bridge.0.error.borrow_mut() = Some(danger(error));
                }
            }
        })
    }

    /// Requests deletion confirmation for one preset.
    pub(crate) fn preset_delete_request(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            if let Some(id) = ProfileBridge::preset_preset_id(&request) {
                *bridge.0.confirm_delete.borrow_mut() = Some(id);
            }
        })
    }

    /// Cancels preset deletion confirmation.
    pub(crate) fn preset_delete_cancel(_cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            *bridge.0.confirm_delete.borrow_mut() = None;
        })
    }

    /// Confirms deletion of the preset awaiting confirmation.
    pub(crate) fn preset_delete_confirm(_cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(id) = bridge.0.confirm_delete.borrow_mut().take() else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            match presets::delete_preset(&target.db, &target.uid, id) {
                Ok(()) => {
                    if bridge
                        .0
                        .editor
                        .borrow()
                        .as_ref()
                        .and_then(|state| state.preset_id)
                        == Some(id)
                    {
                        *bridge.0.editor.borrow_mut() = None;
                        bridge.0.name.borrow_mut().clear();
                    }
                    if *bridge.0.auto_config.borrow() == Some(id) {
                        *bridge.0.auto_config.borrow_mut() = None;
                    }
                    bridge.0.auto_wear.notify_preset_automation_changed();
                    *bridge.0.error.borrow_mut() = None;
                }
                Err(error) => {
                    *bridge.0.error.borrow_mut() =
                        Some(danger(format!("无法删除圣遗物预设：{}", local_db(&error))));
                }
            }
        })
    }

    /// Opens the wear target picker for one preset and the selected character.
    pub(crate) fn preset_wear_open(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(preset_id) = ProfileBridge::preset_preset_id(&request) else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            *bridge.0.error.borrow_mut() = None;
            let target_guid = read_current_preset(&target, preset_id)
                .map(|preset| preset.character_guid)
                .unwrap_or(target.identity);
            *bridge.0.wear.borrow_mut() = Some(WearState {
                preset_id,
                target_guid,
            });
        })
    }

    /// Changes the wear target character.
    pub(crate) fn preset_wear_target(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(preset_id) = ProfileBridge::preset_preset_id(&request) else {
                return;
            };
            let Some(target_guid) = request.get("targetGuid").and_then(Value::as_str) else {
                return;
            };
            *bridge.0.wear.borrow_mut() = Some(WearState {
                preset_id,
                target_guid: target_guid.to_owned(),
            });
        })
    }

    /// Closes the wear target picker without executing.
    pub(crate) fn preset_wear_cancel(_cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            *bridge.0.wear.borrow_mut() = None;
        })
    }

    /// Performs a read-only pre-wear check for one preset and target character.
    #[expect(
        clippy::too_many_lines,
        reason = "one read-only pre-wear projection keeps slot lines, target and cross-character impact together"
    )]
    pub(crate) fn preset_wear_preview(request: Value, _cx: &mut ModuleCx) -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        let Some(preset_id) = ProfileBridge::preset_preset_id(&request) else {
            return json!({ "ok": false, "error": "未找到对应的圣遗物预设" });
        };
        let Some(target_guid) = request.get("targetGuid").and_then(Value::as_str) else {
            return json!({ "ok": false, "error": "未选择穿戴目标角色" });
        };
        let Some(target) = bridge.current_target() else {
            return json!({ "ok": false, "error": "未找到对应的角色详情" });
        };
        let Some(preset) = read_current_preset(&target, preset_id) else {
            return json!({ "ok": false, "error": "圣遗物预设不存在" });
        };
        let target_character = target
            .roster
            .iter()
            .find(|character| identity(character) == target_guid);
        let Some(target_character) = target_character else {
            return json!({ "ok": false, "error": "游戏角色不在当前 UID" });
        };
        let Some(target_numeric) = wear_guid(target_character) else {
            return json!({ "ok": false, "error": "游戏角色缺少游戏内实例编号" });
        };
        let data_arc = bridge
            .0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let data = data_arc.as_deref();
        let target_name = display_name(target_character, data);
        let status = bridge.0.game_proxy.status();
        let mut blocking = None;
        if !status.writable() {
            blocking = Some(
                status
                    .read_only_hint()
                    .unwrap_or("游戏内代理离线或版本不匹配，当前只读")
                    .to_owned(),
            );
        }
        if let Some(active_uid) = bridge.0.game_proxy.active_uid()
            && active_uid != target.uid
        {
            blocking = Some(format!(
                "实际登录 UID {active_uid} 与当前游戏 UID {} 不一致",
                target.uid
            ));
        }
        let artifacts = match bridge.0.game_proxy.artifacts() {
            Ok(artifacts) => artifacts,
            Err(error) => {
                log::warn!("读取游戏圣遗物仓库失败：{error}");
                return json!({
                    "ok": false,
                    "error": "无法读取游戏圣遗物仓库，请稍后重试",
                });
            }
        };
        let resolution = presets::resolve_wear(target_numeric, &preset.slots, &artifacts);
        let slots: Vec<Value> = resolution
            .preview_slots()
            .into_iter()
            .map(|slot| {
                let bound = preset.slot(slot.slot).map(|binding| {
                    format!(
                        "{} +{} · {}",
                        artifact_name(data, &binding.set_key),
                        binding.level,
                        stat_label(&binding.main_stat_key)
                    )
                });
                json!({
                    "slotKey": slot.slot.key(),
                    "label": slot.slot.label(),
                    "ready": slot.ready,
                    "detail": slot.detail,
                    "binding": bound,
                })
            })
            .collect();
        let affected: Vec<String> = resolution
            .affected_guids
            .iter()
            .map(|guid| {
                target
                    .roster
                    .iter()
                    .find(|character| wear_guid(character) == Some(*guid))
                    .map_or_else(
                        || format!("角色 {guid}"),
                        |character| display_name(character, data),
                    )
            })
            .collect();
        let lines: Vec<String> = slots
            .iter()
            .filter_map(|slot| {
                let label = slot.get("label").and_then(Value::as_str)?;
                let detail = slot.get("detail").and_then(Value::as_str)?;
                let binding = slot.get("binding").and_then(Value::as_str);
                Some(match binding {
                    Some(binding) => format!("{label}：{binding} · {detail}"),
                    None => format!("{label}：{detail}"),
                })
            })
            .collect();
        json!({
            "ok": blocking.is_none(),
            "error": blocking,
            "presetId": preset_id,
            "presetName": preset.name,
            "targetGuid": target_guid,
            "targetName": target_name,
            "lines": lines,
            "slots": slots,
            "affected": affected,
            "affectedLine": if affected.is_empty() {
                "不会从其他角色拆下圣遗物".to_owned()
            } else {
                format!("将从其他角色拆下：{}", affected.join("、"))
            },
        })
    }

    /// Executes wear for the open target picker.
    pub(crate) fn preset_wear_confirm(_cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(target) = bridge.current_target() else {
                return;
            };
            let Some(wear) = bridge.0.wear.borrow().clone() else {
                return;
            };
            match bridge.execute_wear(&target, wear.preset_id, &wear.target_guid) {
                Ok(()) => {
                    *bridge.0.error.borrow_mut() = None;
                    *bridge.0.wear.borrow_mut() = None;
                }
                Err(error) => {
                    *bridge.0.error.borrow_mut() =
                        Some(danger(format!("无法穿戴圣遗物预设：{}", local_db(&error))));
                }
            }
        })
    }

    /// Toggles one preset's automatic wear switch.
    pub(crate) fn preset_auto_toggle(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(preset_id) = ProfileBridge::preset_preset_id(&request) else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            let Some(preset) = read_current_preset(&target, preset_id) else {
                return;
            };
            let enabled = preset.automation.enabled;
            let writable = bridge.0.game_proxy.status().writable();
            if !enabled && !writable {
                *bridge.0.error.borrow_mut() = Some(Notice::danger(
                    "游戏内代理离线或版本不匹配，无法开启预设自动穿戴。",
                ));
                return;
            }
            let mut next = preset.automation;
            next.enabled = !enabled;
            let _ = bridge.save_automation(&target.db, &target.uid, preset_id, &next);
        })
    }

    /// Opens or closes the scene/team auto-wear condition editor.
    pub(crate) fn preset_auto_config(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(preset_id) = ProfileBridge::preset_preset_id(&request) else {
                return;
            };
            let mut current = bridge.0.auto_config.borrow_mut();
            if *current == Some(preset_id) {
                *current = None;
            } else {
                *bridge.0.error.borrow_mut() = None;
                *current = Some(preset_id);
            }
        })
    }

    /// Adds the current proxy scene ID to one preset's automation conditions.
    pub(crate) fn preset_scene_add_current(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(preset_id) = ProfileBridge::preset_preset_id(&request) else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            let Some(scene_id) = bridge.0.game_proxy.scene_id() else {
                return;
            };
            let Some(preset) = read_current_preset(&target, preset_id) else {
                return;
            };
            match auto_wear::add_scene_id(&preset.automation.scene_ids, &scene_id.to_string()) {
                Ok(scene_ids) => {
                    let mut next = preset.automation;
                    next.scene_ids = scene_ids;
                    let _ = bridge.save_automation(&target.db, &target.uid, preset_id, &next);
                }
                Err(error) => {
                    *bridge.0.error.borrow_mut() = Some(danger(error));
                }
            }
        })
    }

    /// Adds a manually entered scene ID to one preset's automation conditions.
    pub(crate) fn preset_scene_add(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(preset_id) = ProfileBridge::preset_preset_id(&request) else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            let Some(preset) = read_current_preset(&target, preset_id) else {
                return;
            };
            let raw = request
                .get("raw")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match auto_wear::add_scene_id(&preset.automation.scene_ids, raw) {
                Ok(scene_ids) => {
                    let mut next = preset.automation;
                    next.scene_ids = scene_ids;
                    let _ = bridge.save_automation(&target.db, &target.uid, preset_id, &next);
                }
                Err(error) => {
                    *bridge.0.error.borrow_mut() = Some(danger(error));
                }
            }
        })
    }

    /// Removes one scene ID from one preset's automation conditions.
    pub(crate) fn preset_scene_remove(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(preset_id) = ProfileBridge::preset_preset_id(&request) else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            let Some(preset) = read_current_preset(&target, preset_id) else {
                return;
            };
            let scene_id = request
                .get("sceneId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let mut next = preset.automation;
            next.scene_ids = auto_wear::remove_scene_id(&next.scene_ids, scene_id);
            let _ = bridge.save_automation(&target.db, &target.uid, preset_id, &next);
        })
    }

    /// Toggles one teammate in a preset's team condition.
    pub(crate) fn preset_team_toggle(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(preset_id) = ProfileBridge::preset_preset_id(&request) else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            let Some(preset) = read_current_preset(&target, preset_id) else {
                return;
            };
            let member_guid = request
                .get("memberGuid")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match auto_wear::toggle_team_member(
                &preset.character_guid,
                &preset.automation.team_members,
                member_guid,
            ) {
                Ok(team_members) => {
                    let mut next = preset.automation;
                    next.team_members = team_members;
                    let _ = bridge.save_automation(&target.db, &target.uid, preset_id, &next);
                }
                Err(error) => {
                    *bridge.0.error.borrow_mut() = Some(danger(error));
                }
            }
        })
    }

    /// Clears all teammate conditions for one preset.
    pub(crate) fn preset_team_clear(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            let Some(preset_id) = ProfileBridge::preset_preset_id(&request) else {
                return;
            };
            let Some(target) = bridge.current_target() else {
                return;
            };
            let Some(preset) = read_current_preset(&target, preset_id) else {
                return;
            };
            let mut next = preset.automation;
            next.team_members.clear();
            let _ = bridge.save_automation(&target.db, &target.uid, preset_id, &next);
        })
    }
}

#[cfg(all(test, target_os = "windows"))]
#[path = "profile_bridge_tests.rs"]
mod cached_tests;
