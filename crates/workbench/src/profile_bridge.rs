//! Strongly typed native service bridge for the TSX owned-character page.
//!
//! Roster loading, encyclopedia item resolution, artifact warehouse queries,
//! preset validation and in-game agent wear commands all stay in Rust. The
//! bridge projects lightweight display rows to TSX and keeps the transient
//! preset editor and wear state so navigating to another page preserves it.

use crate::encyclopedia::{Category as EncyclopediaCategory, Data, Encyclopedia, EntryRef};
use crate::error_text::{Notice, danger, local_db, tone_key};
use crate::game_proxy::{
    EquippedSlot, GameProxyAccess, GameProxyStatus,
    protocol::{Artifact as AgentArtifact, ArtifactSlot},
};
use crate::image_cache::{ImageCache, ImageCategory, ImageOutcome, Placeholder};
use crate::inventory::{ArtifactEntry, EquipmentProjection, EquippedArtifact, stat_label};
use crate::local_db::LocalDb;
use crate::presets::{
    self, Automation, Preset, PresetDraft, PresetSlotBinding, Slot, WearOutcome,
    auto_wear::{self, AutoWearSession},
};
use crate::profile::Profile;
use crate::role_data::RoleDataRevisions;
use crate::roster::{self, Character};
use artifact_engine::{FarmControl, FarmProgress, ResourceEngine};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::atomic::Ordering,
};

#[derive(Clone, PartialEq)]
struct EditorState {
    preset_id: Option<i64>,
    character_guid: String,
    character_key: String,
    active_slot: Slot,
    slots: BTreeMap<Slot, PresetSlotBinding>,
    picker: Option<PickerState>,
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
struct PickerState {
    slot: Slot,
    set_key: Option<String>,
    descending: bool,
}

#[derive(Clone, PartialEq)]
struct WearState {
    preset_id: i64,
    target_guid: String,
}

#[derive(Clone, PartialEq)]
struct RefreshedEquipment {
    character_guid: String,
    slots: Vec<EquippedSlot>,
}

#[derive(Clone, PartialEq, Eq)]
struct RosterSourceKey {
    uid: String,
    roster_revision: u64,
}

struct RosterSourceCache {
    key: RosterSourceKey,
    value: Result<Option<Rc<roster::Roster>>, String>,
}

struct EquipmentCache {
    uid: String,
    inventory_revision: u64,
    value: Result<Rc<EquipmentProjection>, String>,
}

#[derive(Clone, PartialEq, Eq)]
struct RosterJsonKey {
    uid: String,
    roster_revision: u64,
    inventory_revision: u64,
    data_present: bool,
}

struct RosterJsonCache {
    key: RosterJsonKey,
    source_ms: Option<i64>,
    value: Value,
}

#[derive(Clone, PartialEq, Eq)]
struct PlannerCacheKey {
    uid: Option<String>,
    roster_revision: u64,
    growth_revision: u64,
    inventory_revision: u64,
    planner_revision: u64,
    data_present: bool,
}

struct PlannerCache {
    key: PlannerCacheKey,
    value: Value,
}

#[derive(Clone, PartialEq, Eq)]
struct GrowthDashboardKey {
    uid: String,
    roster_revision: u64,
    growth_revision: u64,
    inventory_revision: u64,
    data_pointer: usize,
    local_day: String,
}

struct GrowthDashboardCache {
    key: GrowthDashboardKey,
    value: Value,
}

#[derive(Clone, PartialEq, Eq)]
struct ProfileCountsKey {
    uid: String,
    growth_revision: u64,
    presets_revision: u64,
}

struct ProfileCountsCache {
    key: ProfileCountsKey,
    value: Value,
}

#[derive(Default)]
struct ProfileCache {
    roster_source: Option<RosterSourceCache>,
    equipment: Option<EquipmentCache>,
    roster_json: Option<RosterJsonCache>,
    planner: Option<PlannerCache>,
    growth_dashboard: Option<GrowthDashboardCache>,
    counts: Option<ProfileCountsCache>,
}

impl ProfileCache {
    fn clear(&mut self) {
        *self = Self::default();
    }
}

struct Shared {
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    load_error: Option<String>,
    revisions: RoleDataRevisions,
    encyclopedia: Option<Encyclopedia>,
    image_cache: Option<ImageCache>,
    game_proxy: GameProxyAccess,
    auto_wear: AutoWearSession,
    cached_snapshot: RefCell<Option<Value>>,
    cache: RefCell<ProfileCache>,
    planner_revision: Cell<u64>,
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

#[derive(Clone, Default)]
struct ListenerSlot {
    token: u32,
    listener: Option<Callback<Value>>,
}

thread_local! {
    static BRIDGE: RefCell<Option<ProfileBridge>> = const { RefCell::new(None) };
    static LISTENER: RefCell<ListenerSlot> = RefCell::new(ListenerSlot::default());
    static NEXT_TOKEN: Cell<u32> = const { Cell::new(1) };
}

#[cfg(all(any(test, feature = "fixture"), target_os = "windows"))]
pub(crate) mod perf_metrics {
    use std::{cell::Cell, time::Duration};

    #[derive(Clone, Copy, Default)]
    struct Counters {
        snapshots: u64,
        planner: u64,
        roster_cards: u64,
        details: u64,
    }

    thread_local! {
        static COUNTERS: Cell<Counters> = const { Cell::new(Counters {
            snapshots: 0,
            planner: 0,
            roster_cards: 0,
            details: 0,
        }) };
        static LAST_SELECT_MS: Cell<u64> = const { Cell::new(0) };
    }

    fn update(change: impl FnOnce(&mut Counters)) {
        COUNTERS.with(|cell| {
            let mut counters = cell.get();
            change(&mut counters);
            cell.set(counters);
        });
    }

    pub(crate) fn reset() {
        update(|counters| *counters = Counters::default());
        LAST_SELECT_MS.with(|cell| cell.set(0));
    }

    pub(crate) fn snapshot() -> (u64, u64, u64, u64) {
        COUNTERS.with(|cell| {
            let counters = cell.get();
            (
                counters.snapshots,
                counters.planner,
                counters.roster_cards,
                counters.details,
            )
        })
    }

    pub(crate) fn record_snapshot() {
        update(|counters| counters.snapshots += 1);
    }

    pub(crate) fn record_planner() {
        update(|counters| counters.planner += 1);
    }

    pub(crate) fn record_roster_card() {
        update(|counters| counters.roster_cards += 1);
    }

    pub(crate) fn record_detail() {
        update(|counters| counters.details += 1);
    }

    pub(crate) fn record_select_duration(elapsed: Duration) {
        let ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        LAST_SELECT_MS.with(|cell| cell.set(ms));
    }

    #[cfg(feature = "fixture")]
    pub(crate) fn last_select_ms() -> u64 {
        LAST_SELECT_MS.with(Cell::get)
    }
}

struct Target {
    db: LocalDb,
    uid: String,
    identity: String,
    character: Character,
    roster: Vec<Character>,
}

struct DetailView<'a> {
    db: &'a LocalDb,
    uid: &'a str,
    character: &'a Character,
    roster: &'a [Character],
    source_ms: i64,
    data: Option<&'a Data>,
    equipment: &'a EquipmentProjection,
}

struct PresetCtx<'a> {
    view: &'a DetailView<'a>,
    warehouse: &'a [ArtifactEntry],
    status: &'a GameProxyStatus,
    current_scene_id: Option<u32>,
    agent_artifacts: Option<&'a [AgentArtifact]>,
}

struct Description {
    name: String,
    element: String,
    rarity: String,
    entry: Option<EntryRef>,
}

impl ProfileBridge {
    /// Creates the per-shell profile bridge over the shared workbench services.
    #[expect(
        clippy::too_many_arguments,
        reason = "one constructor wires the shared workbench profile services at the shell boundary"
    )]
    pub(crate) fn new(
        db: Result<LocalDb, String>,
        profile: Signal<Profile>,
        load_error: Option<String>,
        revisions: RoleDataRevisions,
        encyclopedia: Option<Encyclopedia>,
        image_cache: Option<ImageCache>,
        game_proxy: GameProxyAccess,
        auto_wear: AutoWearSession,
    ) -> Self {
        Self(Rc::new(Shared {
            db,
            profile,
            load_error,
            revisions,
            encyclopedia,
            image_cache,
            game_proxy,
            auto_wear,
            cached_snapshot: RefCell::new(None),
            cache: RefCell::new(ProfileCache::default()),
            planner_revision: Cell::new(0),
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
        BRIDGE.with(|slot| {
            *slot.borrow_mut() = Some(self.clone());
        });
    }

    /// Recomputes and caches the first snapshot while the native reactive context is active.
    pub(crate) fn prime_cache(&self) {
        *self.0.cached_snapshot.borrow_mut() = Some(self.compute_snapshot());
    }

    fn cached_snapshot(&self) -> Option<Value> {
        self.0.cached_snapshot.borrow().clone()
    }

    fn role_data_revisions(&self) -> (u64, u64, u64) {
        if let Some(snapshot) = self.cached_snapshot()
            && let Some(role_data) = snapshot.get("roleData")
        {
            let read = |key: &str| role_data.get(key).and_then(Value::as_u64).unwrap_or(0);
            return (read("roster"), read("growth"), read("inventory"));
        }
        (
            self.0.revisions.roster.get_untracked(),
            self.0.revisions.growth.get_untracked(),
            self.0.revisions.inventory.get_untracked(),
        )
    }

    fn sync_uid(&self, uid: Option<String>) {
        let initialized = *self.0.uid_initialized.borrow();
        let changed = !initialized || *self.0.uid_seen.borrow() != uid;
        if changed {
            *self.0.uid_initialized.borrow_mut() = true;
            *self.0.uid_seen.borrow_mut() = uid;
            self.reset_transient();
            self.0.cache.borrow_mut().clear();
        }
    }

    fn invalidate_planner(&self) {
        self.0
            .planner_revision
            .set(self.0.planner_revision.get().wrapping_add(1));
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
        self.0.planner.borrow_mut().clear();
        self.invalidate_planner();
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
        let key = RosterSourceKey {
            uid: uid.to_owned(),
            roster_revision,
        };
        {
            let cache = self.0.cache.borrow();
            if let Some(entry) = cache.roster_source.as_ref()
                && entry.key == key
            {
                return entry.value.clone();
            }
        }
        let value = roster::load(db, uid).map(|loaded| loaded.map(Rc::new));
        self.0.cache.borrow_mut().roster_source = Some(RosterSourceCache {
            key,
            value: value.clone(),
        });
        value
    }

    fn equipment_cached(
        &self,
        db: &LocalDb,
        uid: &str,
        inventory_revision: u64,
    ) -> Result<Rc<EquipmentProjection>, String> {
        {
            let cache = self.0.cache.borrow();
            if let Some(entry) = cache.equipment.as_ref()
                && entry.uid == uid
                && entry.inventory_revision == inventory_revision
            {
                return entry.value.clone();
            }
        }
        let value = crate::inventory::equipment_projection(db, uid).map(Rc::new);
        self.0.cache.borrow_mut().equipment = Some(EquipmentCache {
            uid: uid.to_owned(),
            inventory_revision,
            value: value.clone(),
        });
        value
    }

    fn equipment_or_error(
        &self,
        db: &LocalDb,
        uid: &str,
        inventory_revision: u64,
    ) -> Rc<EquipmentProjection> {
        match self.equipment_cached(db, uid, inventory_revision) {
            Ok(projection) => projection,
            Err(error) => Rc::new(EquipmentProjection {
                weapons: Err(error.clone()),
                artifacts: Err(error),
            }),
        }
    }

    fn snapshot(&self) -> Value {
        let snapshot = self.compute_snapshot();
        *self.0.cached_snapshot.borrow_mut() = Some(snapshot.clone());
        snapshot
    }

    fn compute_snapshot(&self) -> Value {
        #[cfg(all(any(test, feature = "fixture"), target_os = "windows"))]
        perf_metrics::record_snapshot();
        let profile = self.0.profile.get();
        let roster_revision = self.0.revisions.roster.get();
        let growth_revision = self.0.revisions.growth.get();
        let inventory_revision = self.0.revisions.inventory.get();
        let proxy_status = self.0.game_proxy.status();
        let _ = self.0.game_proxy.event_revision();
        let presets_revision = self.0.auto_wear.presets_revision().get();
        let role_data = json!({
            "roster": roster_revision,
            "growth": growth_revision,
            "inventory": inventory_revision,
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
        let roster =
            self.roster_json_cached(uid.as_deref(), data, roster_revision, inventory_revision);
        let mut detail = Value::Null;
        if let Some(uid_value) = uid.as_deref()
            && let Some(selected) = self.0.selected.borrow().clone()
            && let Ok(db) = self.0.db.as_ref()
            && let Ok(Some(roster)) = self.roster_source_cached(db, uid_value, roster_revision)
            && let Some(character) = roster
                .characters
                .iter()
                .find(|character| identity(character) == selected)
        {
            let equipment = self.equipment_or_error(db, uid_value, inventory_revision);
            detail = self.detail_json(
                &DetailView {
                    db,
                    uid: uid_value,
                    character,
                    roster: &roster.characters,
                    source_ms: roster.source_ms,
                    data,
                    equipment: &equipment,
                },
                &proxy_status,
            );
        }
        let planner = self.planner_json_cached(
            self.0.db.as_ref(),
            uid.as_deref(),
            data,
            roster_revision,
            growth_revision,
            inventory_revision,
        );
        let writable = proxy_status.writable();
        let proxy = json!({
            "writable": writable,
            "label": proxy_status.label(),
            "detail": proxy_status.detail(),
            "readOnlyHint": proxy_status.read_only_hint(),
        });
        let counts = self.counts_json_cached(uid.as_deref(), growth_revision, presets_revision);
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

    fn counts_json_cached(
        &self,
        uid: Option<&str>,
        growth_revision: u64,
        presets_revision: u64,
    ) -> Value {
        let Some(uid_value) = uid else {
            return json!({ "growth": 0, "presets": 0 });
        };
        let key = ProfileCountsKey {
            uid: uid_value.to_owned(),
            growth_revision,
            presets_revision,
        };
        {
            let cache = self.0.cache.borrow();
            if let Some(entry) = cache.counts.as_ref()
                && entry.key == key
            {
                return entry.value.clone();
            }
        }
        let empty = json!({ "growth": 0, "presets": 0 });
        let value = match self.0.db.as_ref() {
            Ok(db) => db
                .read(|tx| {
                    let (growth, presets) = tx.query_row(
                        "SELECT
                            (SELECT COUNT(*) FROM character_growth_plans WHERE uid = ?1) +
                            (SELECT COUNT(*) FROM weapon_growth_plans WHERE uid = ?1),
                            (SELECT COUNT(*) FROM artifact_presets WHERE uid = ?1)",
                        [uid_value],
                        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
                    )?;
                    Ok((growth.max(0), presets.max(0)))
                })
                .map_or_else(
                    |_| empty.clone(),
                    |(growth, presets)| json!({ "growth": growth, "presets": presets }),
                ),
            Err(_) => empty,
        };
        self.0.cache.borrow_mut().counts = Some(ProfileCountsCache {
            key,
            value: value.clone(),
        });
        value
    }

    fn planner_json_cached(
        &self,
        db: Result<&LocalDb, &String>,
        uid: Option<&str>,
        data: Option<&Data>,
        roster_revision: u64,
        growth_revision: u64,
        inventory_revision: u64,
    ) -> Value {
        let key = PlannerCacheKey {
            uid: uid.map(str::to_owned),
            roster_revision,
            growth_revision,
            inventory_revision,
            planner_revision: self.0.planner_revision.get(),
            data_present: data.is_some(),
        };
        {
            let cache = self.0.cache.borrow();
            if let Some(entry) = cache.planner.as_ref()
                && entry.key == key
            {
                return entry.value.clone();
            }
        }
        #[cfg(all(any(test, feature = "fixture"), target_os = "windows"))]
        perf_metrics::record_planner();
        let cached_roster = match (uid, db.as_ref().ok()) {
            (Some(uid_value), Some(db_value)) => self
                .roster_source_cached(db_value, uid_value, roster_revision)
                .ok()
                .flatten(),
            _ => None,
        };
        let characters = cached_roster
            .as_ref()
            .map_or(&[][..], |roster| roster.characters.as_slice());
        let value = crate::planner::snapshot_json_with_roster(
            db,
            uid,
            data,
            &self.0.planner.borrow(),
            characters,
        );
        self.0.cache.borrow_mut().planner = Some(PlannerCache {
            key,
            value: value.clone(),
        });
        value
    }

    fn roster_json_cached(
        &self,
        uid: Option<&str>,
        data: Option<&Data>,
        roster_revision: u64,
        inventory_revision: u64,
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
        let key = RosterJsonKey {
            uid: uid_value.to_owned(),
            roster_revision,
            inventory_revision,
            data_present: data.is_some(),
        };
        {
            let cache = self.0.cache.borrow();
            if let Some(entry) = cache.roster_json.as_ref()
                && entry.key == key
            {
                let mut value = entry.value.clone();
                if let Some(source_ms) = entry.source_ms
                    && let Some(object) = value.as_object_mut()
                {
                    object.insert("status".into(), status_json(source_ms));
                }
                return value;
            }
        }
        let roster_result = self.roster_source_cached(db, uid_value, roster_revision);
        let (value, source_ms) = match roster_result {
            Ok(Some(roster)) if !roster.characters.is_empty() => {
                let equipment = self.equipment_or_error(db, uid_value, inventory_revision);
                let cards = roster
                    .characters
                    .iter()
                    .map(|character| roster_card_json(character, data, &equipment))
                    .collect::<Vec<_>>();
                (
                    json!({
                        "state": "list",
                        "status": status_json(roster.source_ms),
                        "cards": cards,
                    }),
                    Some(roster.source_ms),
                )
            }
            Ok(_) => (json!({ "state": "empty", "cards": [] }), None),
            Err(error) => (
                json!({
                    "state": "error",
                    "error": danger(error.as_str()).message().to_owned(),
                    "cards": [],
                }),
                None,
            ),
        };
        self.0.cache.borrow_mut().roster_json = Some(RosterJsonCache {
            key,
            source_ms,
            value: value.clone(),
        });
        value
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one character detail projection keeps weapon, talents, artifacts and constellations together"
    )]
    fn detail_json(&self, view: &DetailView<'_>, status: &GameProxyStatus) -> Value {
        #[cfg(all(any(test, feature = "fixture"), target_os = "windows"))]
        perf_metrics::record_detail();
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
        let artifacts = {
            let refreshed = self.0.refreshed.borrow();
            artifacts_json(view, refreshed.as_ref())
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
            "stats": static_stats_json(view, &artifacts),
            "artifacts": artifacts,
            "presets": self.presets_json(view, status),
        })
    }

    fn presets_json(&self, view: &DetailView<'_>, status: &GameProxyStatus) -> Value {
        let writable = status.writable();
        let current_scene_id = self.0.game_proxy.scene_id();
        let agent_artifacts: Option<Vec<AgentArtifact>> = if writable {
            self.0.game_proxy.artifacts().ok()
        } else {
            None
        };
        let (warehouse, warehouse_error): (&[ArtifactEntry], Option<Notice>) =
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
                };
                let cards = stored
                    .iter()
                    .enumerate()
                    .map(|(index, preset)| {
                        preset_card_json(
                            index,
                            preset,
                            &ctx,
                            &self.0,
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
}

fn identity(character: &Character) -> String {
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

fn element_label(value: &str) -> &str {
    match value {
        "Anemo" => "风",
        "Geo" => "岩",
        "Electro" => "雷",
        "Dendro" => "草",
        "Hydro" => "水",
        "Pyro" => "火",
        "Cryo" => "冰",
        other => other,
    }
}

const fn encyclopedia_element_label(
    element: crate::encyclopedia::entities::Element,
) -> &'static str {
    use crate::encyclopedia::entities::Element;
    match element {
        Element::Pyro => "火",
        Element::Hydro => "水",
        Element::Anemo => "风",
        Element::Electro => "雷",
        Element::Dendro => "草",
        Element::Cryo => "冰",
        Element::Geo => "岩",
    }
}

fn traveler_name(config_id: Option<&str>) -> &'static str {
    match config_id {
        Some("10000005") => "空",
        Some("10000007") => "荧",
        _ => "旅行者",
    }
}

fn describe(character: &Character, data: Option<&Data>) -> Description {
    let entry = data
        .and_then(|data| data.by_good_key(&character.key))
        .filter(|entry| entry.category() == EncyclopediaCategory::Characters);
    let name = entry.zip(data).map_or_else(
        || "未识别的角色".to_owned(),
        |(entry, data)| {
            if data
                .character(entry)
                .is_some_and(genshin_go_core::encyclopedia::entities::Character::is_traveler)
            {
                traveler_name(character.config_id.as_deref()).to_owned()
            } else {
                data.name(entry).to_owned()
            }
        },
    );
    let element = character
        .element
        .as_deref()
        .map(element_label)
        .map(str::to_owned)
        .or_else(|| {
            entry
                .zip(data)
                .and_then(|(entry, data)| data.character(entry))
                .and_then(|character| character.element)
                .map(encyclopedia_element_label)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "未知".into());
    let rarity = entry
        .zip(data)
        .and_then(|(entry, data)| data.rarity(entry))
        .map_or_else(|| "未知".into(), |rarity| format!("{} 星", rarity.value()));
    Description {
        name,
        element,
        rarity,
        entry,
    }
}

fn display_name(character: &Character, data: Option<&Data>) -> String {
    data.and_then(|data| data.by_good_key(&character.key))
        .filter(|entry| entry.category() == EncyclopediaCategory::Characters)
        .zip(data)
        .map_or_else(
            || "未识别的角色".to_owned(),
            |(entry, data)| data.name(entry).to_owned(),
        )
}

fn artifact_name(data: Option<&Data>, set_key: &str) -> String {
    data.and_then(|data| {
        crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::ArtifactSets, set_key)
    })
    .zip(data)
    .map_or_else(
        || "未识别的圣遗物".to_owned(),
        |(entry, data)| data.name(entry).to_owned(),
    )
}

fn status_json(source_ms: i64) -> Value {
    let time = crate::profile::snapshot_time(source_ms);
    match time {
        Some(time) => json!({
            "known": true,
            "source": "内置抓包",
            "display": time.display,
            "relative": time.relative,
            "stale": time.stale,
            "staleLabel": if time.stale { Some("数据已过期") } else { None },
        }),
        None => json!({
            "known": false,
            "source": "内置抓包",
            "display": null,
            "relative": null,
            "stale": false,
            "staleLabel": null,
        }),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one roster card projection keeps avatar, weapon, artifact and talent summaries together"
)]
fn roster_card_json(
    character: &Character,
    data: Option<&Data>,
    equipment: &EquipmentProjection,
) -> Value {
    #[cfg(all(any(test, feature = "fixture"), target_os = "windows"))]
    perf_metrics::record_roster_card();
    let element = character
        .element
        .as_deref()
        .map_or_else(String::new, |value| element_label(value).to_owned());
    let element_key = character.element.as_deref().unwrap_or("none");
    let target = data.and_then(|data| {
        crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Characters, &character.key)
    });
    let name = target.zip(data).map_or_else(
        || character.key.clone(),
        |(entry, data)| {
            if data
                .character(entry)
                .is_some_and(genshin_go_core::encyclopedia::entities::Character::is_traveler)
            {
                traveler_name(character.config_id.as_deref()).to_owned()
            } else {
                data.name(entry).to_owned()
            }
        },
    );
    let rarity = character_rarity(data, &character.key);
    let weapon_type_key = target
        .zip(data)
        .and_then(|(entry, data)| data.character(entry))
        .map(|row| row.weapon_type.as_key());
    let weapon_type_label_value =
        weapon_type_key.map_or_else(|| "未知".to_owned(), weapon_type_label);
    let equipped_weapon = equipment.first_weapon(&character.key);
    let weapon = equipped_weapon.map_or(Value::Null, |weapon| {
        let entry = data.and_then(|data| {
            crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Weapons, &weapon.key)
        });
        let weapon_name = entry.zip(data).map_or_else(
            || weapon.key.clone(),
            |(entry, data)| data.name(entry).to_owned(),
        );
        let rarity = entry
            .zip(data)
            .and_then(|(entry, data)| data.rarity(entry))
            .map_or(4, crate::encyclopedia::entities::Rarity::value);
        json!({
            "key": weapon.key,
            "name": weapon_name,
            "level": weapon.level,
            "refinement": weapon.refinement,
            "ascension": weapon.ascension,
            "rarity": rarity,
            "icon": {
                "kind": "weapon",
                "key": weapon.key,
                "rarity": rarity,
            },
        })
    });
    let artifact_set = equipment
        .artifacts
        .as_ref()
        .ok()
        .and_then(Option::as_ref)
        .and_then(|projection| {
            let artifacts = projection.for_character(&character.key);
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for artifact in artifacts {
                *counts.entry(artifact.set_key.as_str()).or_default() += 1;
            }
            let best_key = counts
                .into_iter()
                .max_by_key(|(set_key, count)| (*count, *set_key))
                .map(|(set_key, _)| set_key)?;
            artifacts
                .iter()
                .find(|artifact| artifact.set_key == best_key)
                .map(|artifact| {
                    let set_name = artifact_name(data, &artifact.set_key);
                    let rarity = artifact.rarity;
                    let set_key = artifact.set_key.clone();
                    let slot = artifact.slot_key.clone();
                    json!({
                        "setKey": set_key,
                        "name": set_name,
                        "slot": slot,
                        "rarity": rarity,
                        "icon": {
                            "kind": "artifact",
                            "setKey": set_key,
                            "slot": slot,
                            "rarity": rarity,
                        },
                    })
                })
        })
        .unwrap_or(Value::Null);
    json!({
        "identity": identity(character),
        "key": character.key,
        "elementKey": element_key,
        "elementLabel": element,
        "elementBadge": if element.is_empty() { None } else { Some(format!("{element}元素")) },
        "testIdOpen": format!("roster-character-open-{}-{element_key}", character.key),
        "testIdIcon": format!("roster-character-icon-{}-{element_key}", character.key),
        "name": name,
        "level": character.level,
        "ascension": character.ascension,
        "constellation": character.constellation,
        "constellationLabel": format!("{}命", character.constellation),
        "rarity": rarity,
        "weaponTypeKey": weapon_type_key,
        "weaponTypeLabel": weapon_type_label_value,
        "levelLine": format!(
            "等级 {} · 突破 {} · 命座 {}",
            character.level, character.ascension, character.constellation
        ),
        "talentLine": format!(
            "天赋：{}、{}、{}",
            character.talent.auto, character.talent.skill, character.talent.burst
        ),
        "talents": [character.talent.auto, character.talent.skill, character.talent.burst],
        "growthKey": growth_item_key(character, data),
        "weapon": weapon,
        "artifactSet": artifact_set,
        "icon": {
            "kind": "character",
            "key": character.key,
            "configId": character.config_id,
            "rarity": rarity,
        },
        "gachaIcon": {
            "kind": "gacha",
            "key": character.key,
            "configId": character.config_id,
            "rarity": rarity,
        },
    })
}

fn weapon_type_label(value: &str) -> String {
    match value {
        "Sword" => "单手剑",
        "Claymore" => "双手剑",
        "Polearm" => "长柄武器",
        "Bow" => "弓",
        "Catalyst" => "法器",
        other => other,
    }
    .to_owned()
}

fn character_rarity(data: Option<&Data>, key: &str) -> Option<u8> {
    let data = data?;
    let entry = crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Characters, key)?;
    data.rarity(entry)
        .map(crate::encyclopedia::entities::Rarity::value)
}

fn data_skill_depot<'a>(
    character: &'a crate::encyclopedia::entities::Character,
    element: Option<&str>,
) -> Option<&'a crate::encyclopedia::entities::SkillDepot> {
    use crate::encyclopedia::entities::{CharacterDepots, Element};
    match &character.skill_depots {
        CharacterDepots::Single(depot) => Some(depot.as_ref()),
        CharacterDepots::Traveler(traveler) => {
            let wanted = element
                .and_then(|value| {
                    Element::ALL
                        .iter()
                        .copied()
                        .find(|item| item.as_key() == value)
                })
                .unwrap_or(Element::Anemo);
            traveler
                .skill_depots
                .iter()
                .find(|depot| depot.element == wanted)
                .map(|depot| &depot.skills)
        }
    }
}

fn ability_icon_ref(
    kind: &str,
    character: &Character,
    slot: &str,
    index: Option<usize>,
    rarity: u8,
) -> Value {
    json!({
        "kind": kind,
        "key": character.key,
        "configId": character.config_id,
        "element": character.element,
        "slot": slot,
        "index": index.map(|value| value.to_string()),
        "rarity": rarity,
    })
}

fn growth_item_key(character: &Character, data: Option<&Data>) -> String {
    use crate::encyclopedia::entities::{Element, TravelerGrowthKey};
    let Some(data) = data else {
        return character.key.clone();
    };
    let Some(entry) = crate::item_icon::resolve_item_entry(
        data,
        EncyclopediaCategory::Characters,
        &character.key,
    ) else {
        return character.key.clone();
    };
    let Some(row) = data.character(entry) else {
        return character.key.clone();
    };
    if row.is_traveler() {
        let element = character
            .element
            .as_deref()
            .and_then(|value| {
                Element::ALL
                    .iter()
                    .copied()
                    .find(|item| item.as_key() == value)
            })
            .unwrap_or(Element::Anemo);
        return TravelerGrowthKey::for_element(element).as_key().to_owned();
    }
    data.internal_id(entry)
        .map_or_else(|| character.key.clone(), |id| id.to_string())
}

#[expect(
    clippy::too_many_lines,
    reason = "one weapon projection keeps equipped stats, icon and fallback state together"
)]
fn weapon_json(view: &DetailView<'_>) -> Value {
    let weapon_type = view
        .data
        .and_then(|data| {
            crate::item_icon::resolve_item_entry(
                data,
                EncyclopediaCategory::Characters,
                &view.character.key,
            )
        })
        .zip(view.data)
        .and_then(|(entry, data)| data.character(entry))
        .map_or("Sword", |row| row.weapon_type.as_key());
    let equipped = view.equipment.first_weapon(&view.character.key);
    let Some(weapon) = equipped else {
        return json!({
            "equipped": false,
            "key": Value::Null,
            "name": format!("未装备{}", weapon_type_label(weapon_type)),
            "weaponTypeKey": weapon_type,
            "weaponTypeLabel": weapon_type_label(weapon_type),
            "level": 0,
            "refinement": 0,
            "ascension": 0,
            "baseAttack": Value::Null,
            "secondaryLabel": Value::Null,
            "secondaryValue": Value::Null,
            "rarity": Value::Null,
            "icon": Value::Null,
            "testId": "profile-character-detail-weapon",
            "iconTestId": "profile-character-detail-weapon-icon",
        });
    };
    let entry = view.data.and_then(|data| {
        crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Weapons, &weapon.key)
    });
    let (name, rarity, base_attack, secondary_label, secondary_value) =
        entry.zip(view.data).map_or_else(
            || {
                (
                    weapon.key.clone(),
                    4_u8,
                    Value::Null,
                    Value::Null,
                    Value::Null,
                )
            },
            |(entry, data)| {
                let row = data.weapon(entry);
                let rarity = row.map_or(4, |row| row.rarity.value());
                let base_attack = row
                    .and_then(|row| {
                        data.growth().and_then(|growth| {
                            crate::encyclopedia::calc::weapon_stats(
                                row,
                                growth,
                                crate::encyclopedia::calc::WeaponTrial::new(
                                    weapon.level,
                                    weapon.ascension,
                                    weapon.refinement,
                                ),
                            )
                            .ok()
                        })
                    })
                    .map(|stats| format!("{:.0}", stats.attack))
                    .or_else(|| row.map(|row| format!("{:.0}", row.base_attack)))
                    .map_or(Value::Null, Value::String);
                let secondary = row
                    .and_then(|row| {
                        let stat = row.secondary_stat?;
                        let label = stat_label(stat.as_key()).to_owned();
                        let value = row.secondary_stat_text.clone().unwrap_or_else(|| {
                            format!("{:.1}%", row.base_secondary_stat.unwrap_or(0.0) * 100.0)
                        });
                        Some((label, value))
                    })
                    .map_or((Value::Null, Value::Null), |(label, value)| {
                        (Value::String(label), Value::String(value))
                    });
                (
                    data.name(entry).to_owned(),
                    rarity,
                    base_attack,
                    secondary.0,
                    secondary.1,
                )
            },
        );
    json!({
        "equipped": true,
        "key": weapon.key,
        "name": name,
        "weaponTypeKey": weapon_type,
        "weaponTypeLabel": weapon_type_label(weapon_type),
        "level": weapon.level,
        "refinement": weapon.refinement,
        "ascension": weapon.ascension,
        "baseAttack": base_attack,
        "secondaryLabel": secondary_label,
        "secondaryValue": secondary_value,
        "rarity": rarity,
        "icon": {
            "kind": "weapon",
            "key": weapon.key,
            "rarity": rarity,
        },
        "testId": "profile-character-detail-weapon",
        "iconTestId": "profile-character-detail-weapon-icon",
    })
}

fn is_percent_stat(key: &str) -> bool {
    key.ends_with('_')
}

fn format_good_stat(key: &str, value: f64) -> String {
    if is_percent_stat(key) {
        format!("{value:.1}%")
    } else {
        format!("{value:.0}")
    }
}

fn format_fraction_stat(key: &str, value: f64) -> String {
    if is_percent_stat(key) {
        format!("{:.1}%", value * 100.0)
    } else {
        format!("{value:.0}")
    }
}

fn equipped_snapshot<'a>(
    view: &'a DetailView<'_>,
) -> (Option<&'a str>, &'a [EquippedArtifact], Option<&'a str>) {
    match &view.equipment.artifacts {
        Ok(Some(projection)) => (
            Some(projection.captured_at.as_str()),
            projection.for_character(&view.character.key),
            None,
        ),
        Ok(None) => (None, &[], None),
        Err(error) => (None, &[], Some(error.as_str())),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one artifact projection keeps the snapshot status, five slot rows, set effects and refreshed equipment together"
)]
fn artifacts_json(view: &DetailView<'_>, refreshed: Option<&RefreshedEquipment>) -> Value {
    let (captured_at, artifacts, artifact_error) = equipped_snapshot(view);
    let by_slot: BTreeMap<&str, &crate::inventory::EquippedArtifact> = artifacts
        .iter()
        .map(|artifact| (artifact.slot_key.as_str(), artifact))
        .collect();
    let snapshot_available = captured_at.is_some();
    let mut slots = Vec::new();
    if snapshot_available && artifact_error.is_none() {
        for slot in Slot::ALL {
            let test_id = format!("profile-character-detail-artifact-{}", slot.key());
            if let Some(artifact) = by_slot.get(slot.key()) {
                let content = format!(
                    "{} · {} · +{} · {}",
                    slot.label(),
                    artifact_name(view.data, &artifact.set_key),
                    artifact.level,
                    stat_label(&artifact.main_stat_key)
                );
                let main_value = view.data.and_then(|data| data.growth()).and_then(|growth| {
                    let rarity =
                        crate::encyclopedia::entities::Rarity::from_value(artifact.rarity).ok()?;
                    let stat =
                        crate::encyclopedia::keys::StatKey::from_key(&artifact.main_stat_key)
                            .ok()?;
                    growth
                        .artifact_main_stats
                        .value(rarity, artifact.level, stat)
                        .ok()
                });
                let main_stat_value = main_value.map_or_else(String::new, |value| {
                    format_fraction_stat(&artifact.main_stat_key, value)
                });
                let substats: Vec<Value> = artifact
                    .substats
                    .iter()
                    .map(|stat| {
                        json!({
                            "key": stat.key,
                            "label": stat_label(&stat.key),
                            "value": format_good_stat(&stat.key, stat.value),
                            "raw": stat.value,
                            "rolls": stat.rolls.len(),
                        })
                    })
                    .collect();
                let substats_text = artifact
                    .substats
                    .iter()
                    .map(|stat| {
                        format!(
                            "{} +{}",
                            stat_label(&stat.key),
                            format_good_stat(&stat.key, stat.value)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                slots.push(json!({
                    "slotKey": slot.key(),
                    "slotLabel": slot.label(),
                    "testId": test_id,
                    "content": content,
                    "hasArtifact": true,
                    "setKey": artifact.set_key,
                    "setName": artifact_name(view.data, &artifact.set_key),
                    "rarity": artifact.rarity,
                    "level": artifact.level,
                    "mainStatKey": artifact.main_stat_key,
                    "mainStatLabel": stat_label(&artifact.main_stat_key),
                    "mainStatValue": main_stat_value,
                    "substats": substats,
                    "substatsText": substats_text,
                    "icon": {
                        "kind": "artifact",
                        "setKey": artifact.set_key,
                        "slot": slot.key(),
                        "rarity": artifact.rarity,
                    },
                    "iconTestId": format!(
                        "profile-character-detail-artifact-icon-{}",
                        slot.key()
                    ),
                }));
            } else {
                slots.push(json!({
                    "slotKey": slot.key(),
                    "slotLabel": slot.label(),
                    "testId": test_id,
                    "content": format!("{} · 空位", slot.label()),
                    "hasArtifact": false,
                    "setKey": Value::Null,
                    "setName": Value::Null,
                    "rarity": Value::Null,
                    "level": Value::Null,
                    "mainStatKey": Value::Null,
                    "mainStatLabel": Value::Null,
                    "mainStatValue": Value::Null,
                    "substats": [],
                    "substatsText": "",
                    "icon": null,
                    "iconTestId": null,
                }));
            }
        }
    }
    let mut set_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut set_first: BTreeMap<&str, &crate::inventory::EquippedArtifact> = BTreeMap::new();
    for artifact in artifacts {
        *set_counts.entry(artifact.set_key.as_str()).or_default() += 1;
        set_first
            .entry(artifact.set_key.as_str())
            .or_insert(artifact);
    }
    let set_effects: Vec<Value> = set_counts
        .iter()
        .filter(|(_, count)| **count >= 2)
        .map(|(set_key, count)| {
            let entry = view.data.and_then(|data| {
                crate::item_icon::resolve_item_entry(
                    data,
                    EncyclopediaCategory::ArtifactSets,
                    set_key,
                )
            });
            let (set_name, two_piece, four_piece, rarity) = entry
                .zip(view.data)
                .and_then(|(entry, data)| {
                    let set = data.artifact_set(entry)?;
                    Some((
                        set.name.clone(),
                        set.two_piece_effect.clone().unwrap_or_default(),
                        set.four_piece_effect.clone().unwrap_or_default(),
                        set.rarities
                            .iter()
                            .map(|row| row.value())
                            .max()
                            .unwrap_or(5),
                    ))
                })
                .unwrap_or_else(|| {
                    (
                        artifact_name(view.data, set_key),
                        String::new(),
                        String::new(),
                        5,
                    )
                });
            let slot = set_first
                .get(set_key)
                .map_or("flower", |artifact| artifact.slot_key.as_str());
            let mut effects = Vec::new();
            if !two_piece.is_empty() {
                effects.push(json!({"pieces": 2, "text": two_piece}));
            }
            if !four_piece.is_empty() && *count >= 4 {
                effects.push(json!({"pieces": 4, "text": four_piece}));
            }
            json!({
                "setKey": set_key,
                "setName": set_name,
                "count": count,
                "rarity": rarity,
                "icon": {
                    "kind": "artifact",
                    "setKey": set_key,
                    "slot": slot,
                    "rarity": rarity,
                },
                "effects": effects,
                "twoPiece": two_piece,
                "fourPiece": four_piece,
            })
        })
        .collect();
    let refreshed_json = refreshed
        .filter(|refreshed| refreshed.character_guid == identity(view.character))
        .map(|refreshed| {
            let rows = ArtifactSlot::ALL
                .into_iter()
                .map(|slot| {
                    let content = if refreshed.slots.iter().any(|equipped| equipped.slot == slot) {
                        format!("{} · 已装备", slot.label())
                    } else {
                        format!("{} · 空位", slot.label())
                    };
                    json!({
                        "slotKey": slot.key(),
                        "testId": format!("profile-character-detail-refreshed-{}", slot.key()),
                        "content": content,
                    })
                })
                .collect::<Vec<_>>();
            json!({
                "title": "装备实时刷新",
                "slots": rows,
            })
        });
    let (captured_text, stale) = match captured_at {
        Some(raw) => {
            let time = crate::profile::snapshot_time_from_raw(raw);
            let text = time.as_ref().map_or_else(
                || {
                    format!(
                        "采集时间：{}",
                        crate::inventory::archive::CaptureTime::format_display(raw)
                    )
                },
                |time| format!("采集时间：{} · {}", time.display, time.relative),
            );
            (Some(text), time.as_ref().is_some_and(|time| time.stale))
        }
        None => (None, false),
    };
    json!({
        "error": artifact_error.as_ref().map(|error| {
            danger(format!(
                "无法读取圣遗物快照：{}",
                local_db(error)
            ))
            .message()
            .to_owned()
        }),
        "hasSnapshot": snapshot_available,
        "capturedText": captured_text,
        "stale": stale,
        "staleLabel": if stale { Some("数据已过期") } else { None },
        "emptyText": "暂无穿戴圣遗物快照",
        "count": artifacts.len(),
        "slots": slots,
        "setEffects": set_effects,
        "refreshed": refreshed_json,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one static panel projection keeps base, weapon and artifact stat aggregation together"
)]
#[expect(
    clippy::collapsible_if,
    reason = "one static panel projection keeps base, weapon and artifact stat aggregation together"
)]
fn static_stats_json(view: &DetailView<'_>, artifacts: &Value) -> Value {
    use crate::encyclopedia::calc;
    let character_entry = view.data.and_then(|data| {
        crate::item_icon::resolve_item_entry(
            data,
            EncyclopediaCategory::Characters,
            &view.character.key,
        )
    });
    let data_character = character_entry
        .zip(view.data)
        .and_then(|(entry, data)| data.character(entry));
    let mut hp = data_character
        .and_then(|row| row.base_stats.map(|stats| stats.hp))
        .unwrap_or(0.0);
    let mut attack = data_character
        .and_then(|row| row.base_stats.map(|stats| stats.attack))
        .unwrap_or(0.0);
    let mut defense = data_character
        .and_then(|row| row.base_stats.map(|stats| stats.defense))
        .unwrap_or(0.0);
    let mut crit_rate = data_character
        .and_then(|row| row.base_stats.map(|stats| stats.crit_rate))
        .unwrap_or(0.05);
    let mut crit_damage = data_character
        .and_then(|row| row.base_stats.map(|stats| stats.crit_damage))
        .unwrap_or(0.5);
    let mut hp_pct = 0.0;
    let mut attack_pct = 0.0;
    let mut defense_pct = 0.0;
    let mut elemental_mastery = 0.0;
    let mut energy_recharge = 0.0;
    if let (Some(character), Some(growth)) =
        (data_character, view.data.and_then(|data| data.growth()))
    {
        if let Ok(stats) = calc::character_stats(
            character,
            growth,
            calc::CharacterTrial::new(
                view.character.level.clamp(1, 100),
                view.character.ascension.min(6),
            )
            .with_constellation(view.character.constellation.min(6)),
        ) {
            hp = stats.hp;
            attack = stats.attack;
            defense = stats.defense;
            crit_rate = stats.crit_rate;
            crit_damage = stats.crit_damage;
            if let Some(specialized) = stats.specialized {
                apply_stat_fraction(
                    specialized.stat.as_key(),
                    specialized.value,
                    &mut hp,
                    &mut attack,
                    &mut defense,
                    &mut hp_pct,
                    &mut attack_pct,
                    &mut defense_pct,
                    &mut crit_rate,
                    &mut crit_damage,
                    &mut elemental_mastery,
                    &mut energy_recharge,
                );
            }
            if let Some(data) = view.data
                && let Some(weapon_entry) = weapon_entry_for(view, data)
                && let Some(weapon) = data.weapon(weapon_entry)
                && let Ok(stats) = calc::weapon_stats(
                    weapon,
                    growth,
                    calc::WeaponTrial::new(
                        view.character.level.min(90),
                        view.character.ascension.min(6),
                        1,
                    ),
                )
            {
                attack += stats.attack;
                if let Some(secondary) = stats.secondary {
                    apply_stat_fraction(
                        secondary.stat.as_key(),
                        secondary.value,
                        &mut hp,
                        &mut attack,
                        &mut defense,
                        &mut hp_pct,
                        &mut attack_pct,
                        &mut defense_pct,
                        &mut crit_rate,
                        &mut crit_damage,
                        &mut elemental_mastery,
                        &mut energy_recharge,
                    );
                }
            }
        }
    }
    let growth = view.data.and_then(|data| data.growth());
    if let Some(slots) = artifacts.get("slots").and_then(Value::as_array) {
        for slot in slots {
            if !slot
                .get("hasArtifact")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                continue;
            }
            let key = slot
                .get("mainStatKey")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let rarity = slot
                .get("rarity")
                .and_then(Value::as_u64)
                .and_then(|value| u8::try_from(value).ok())
                .unwrap_or(5);
            let level = slot
                .get("level")
                .and_then(Value::as_u64)
                .and_then(|value| u8::try_from(value).ok())
                .unwrap_or(0);
            if let (Some(growth), Ok(stat), Ok(rarity)) = (
                growth,
                crate::encyclopedia::keys::StatKey::from_key(key),
                crate::encyclopedia::entities::Rarity::from_value(rarity),
            ) && let Ok(value) = growth.artifact_main_stats.value(rarity, level, stat)
            {
                apply_stat_fraction(
                    key,
                    value,
                    &mut hp,
                    &mut attack,
                    &mut defense,
                    &mut hp_pct,
                    &mut attack_pct,
                    &mut defense_pct,
                    &mut crit_rate,
                    &mut crit_damage,
                    &mut elemental_mastery,
                    &mut energy_recharge,
                );
            }
            if let Some(substats) = slot.get("substats").and_then(Value::as_array) {
                for substat in substats {
                    let key = substat
                        .get("key")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let raw = substat.get("raw").and_then(Value::as_f64).unwrap_or(0.0);
                    let value = if is_percent_stat(key) {
                        raw / 100.0
                    } else {
                        raw
                    };
                    apply_stat_fraction(
                        key,
                        value,
                        &mut hp,
                        &mut attack,
                        &mut defense,
                        &mut hp_pct,
                        &mut attack_pct,
                        &mut defense_pct,
                        &mut crit_rate,
                        &mut crit_damage,
                        &mut elemental_mastery,
                        &mut energy_recharge,
                    );
                }
            }
        }
    }
    let final_hp = hp * (1.0 + hp_pct);
    let final_attack = attack * (1.0 + attack_pct);
    let final_defense = defense * (1.0 + defense_pct);
    json!({
        "summary": "基础 + 武器 + 圣遗物词条汇总",
        "rows": [
            {"label": "生命值上限", "value": format!("{final_hp:.0}"), "testId": "profile-character-detail-stat-hp"},
            {"label": "攻击力", "value": format!("{final_attack:.0}"), "testId": "profile-character-detail-stat-attack"},
            {"label": "防御力", "value": format!("{final_defense:.0}"), "testId": "profile-character-detail-stat-defense"},
            {"label": "元素精通", "value": format!("{elemental_mastery:.0}"), "testId": "profile-character-detail-stat-elemental-mastery"},
            {"label": "暴击率 / 暴击伤害", "value": format!("{:.1}% / {:.1}%", crit_rate * 100.0, crit_damage * 100.0), "testId": "profile-character-detail-stat-crit-pair"},
            {"label": "元素充能效率", "value": format!("{:.1}%", (1.0 + energy_recharge) * 100.0), "testId": "profile-character-detail-stat-energy-recharge"},
        ],
    })
}

fn weapon_entry_for(view: &DetailView<'_>, data: &Data) -> Option<crate::encyclopedia::EntryRef> {
    let equipped = view.equipment.first_weapon(&view.character.key)?;
    crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Weapons, &equipped.key)
}

#[expect(
    clippy::too_many_arguments,
    reason = "one flat accumulator keeps every static panel stat updated from the same entry point"
)]
fn apply_stat_fraction(
    key: &str,
    value: f64,
    hp: &mut f64,
    attack: &mut f64,
    defense: &mut f64,
    hp_pct: &mut f64,
    attack_pct: &mut f64,
    defense_pct: &mut f64,
    crit_rate: &mut f64,
    crit_damage: &mut f64,
    elemental_mastery: &mut f64,
    energy_recharge: &mut f64,
) {
    match key {
        "hp" => *hp += value,
        "hp_" => *hp_pct += value,
        "atk" => *attack += value,
        "atk_" => *attack_pct += value,
        "def" => *defense += value,
        "def_" => *defense_pct += value,
        "eleMas" => *elemental_mastery += value,
        "enerRech_" => *energy_recharge += value,
        "critRate_" => *crit_rate += value,
        "critDMG_" => *crit_damage += value,
        _ => {}
    }
}

fn notice_json(notice: &Notice) -> Value {
    json!({
        "tone": tone_key(notice.tone()),
        "message": notice.message(),
    })
}

fn wear_guid(character: &Character) -> Option<u64> {
    character
        .guid
        .as_deref()
        .map(str::trim)
        .filter(|guid| !guid.is_empty())
        .and_then(|guid| guid.parse().ok())
}

fn wear_gate(status: &GameProxyStatus, proxy: &GameProxyAccess, uid: &str) -> (bool, String) {
    if !status.writable() {
        return (
            false,
            status
                .read_only_hint()
                .unwrap_or("游戏内代理不可用，已禁用穿戴。")
                .to_owned(),
        );
    }
    match proxy.active_uid() {
        None => (false, "代理未上报已验证的实际登录 UID，已禁用穿戴。".into()),
        Some(active) if active != uid => (
            false,
            format!("实际登录 UID {active} 与当前浏览 UID {uid} 不一致，已禁用穿戴。"),
        ),
        Some(_) => (true, String::new()),
    }
}

fn binding_text(
    data: Option<&Data>,
    binding: &PresetSlotBinding,
    warehouse: &[ArtifactEntry],
) -> String {
    let mut text = format!(
        "{} +{} {}",
        artifact_name(data, &binding.set_key),
        binding.level,
        stat_label(&binding.main_stat_key)
    );
    if is_missing(binding, warehouse) {
        text.push_str("（缺失）");
    }
    text
}

fn is_missing(binding: &PresetSlotBinding, warehouse: &[ArtifactEntry]) -> bool {
    !warehouse.is_empty()
        && !warehouse
            .iter()
            .any(|artifact| artifact.instance_guid == binding.instance_guid)
}

fn slot_summary(preset: &Preset, data: Option<&Data>, warehouse: &[ArtifactEntry]) -> String {
    Slot::ALL
        .into_iter()
        .map(|slot| match preset.slot(slot) {
            Some(binding) => format!(
                "{}：{}",
                slot.label(),
                binding_text(data, binding, warehouse)
            ),
            None => format!("{}：空位", slot.label()),
        })
        .collect::<Vec<_>>()
        .join(" ｜ ")
}

fn automation_status_text(
    enabled: bool,
    writable: bool,
    global_auto_enabled: bool,
) -> &'static str {
    match (enabled, writable, global_auto_enabled) {
        (true, true, true) => "自动穿戴：已开启",
        (true, true, false) => "自动穿戴：已开启（等待全局自动穿戴开启）",
        (true, false, _) => "自动穿戴：已开启（代理离线）",
        (false, true, _) => "自动穿戴：未开启",
        (false, false, _) => "自动穿戴：未开启（代理离线）",
    }
}

fn scene_summary(automation: &Automation) -> String {
    if automation.scene_ids.is_empty() {
        "场景条件：不限制".into()
    } else {
        format!("场景条件：{}", automation.scene_ids.join("、"))
    }
}

fn team_summary(
    preset: &Preset,
    owner_name: &str,
    roster: &[Character],
    data: Option<&Data>,
) -> String {
    let teammates: Vec<String> = preset
        .automation
        .team_members
        .iter()
        .map(|member| member.trim())
        .filter(|member| !member.is_empty() && *member != preset.character_guid.trim())
        .map(|guid| {
            roster
                .iter()
                .find(|member| identity(member) == guid)
                .map_or_else(
                    || "未识别的角色".to_owned(),
                    |member| display_name(member, data),
                )
        })
        .collect();
    if teammates.is_empty() {
        "队伍条件：不限制".into()
    } else {
        format!("队伍条件：{} + {}", owner_name, teammates.join("、"))
    }
}

fn team_names(preset: &Preset, roster: &[Character], data: Option<&Data>) -> Vec<String> {
    preset
        .automation
        .team_members
        .iter()
        .map(|member| member.trim())
        .filter(|member| !member.is_empty() && *member != preset.character_guid.trim())
        .map(|guid| {
            roster
                .iter()
                .find(|member| identity(member) == guid)
                .map_or_else(
                    || "未识别的角色".to_owned(),
                    |member| display_name(member, data),
                )
        })
        .collect()
}

fn automation_conditions_summary(
    preset: &Preset,
    owner_name: &str,
    roster: &[Character],
    data: Option<&Data>,
) -> String {
    let scenes = if preset.automation.scene_ids.is_empty() {
        "不限".to_owned()
    } else {
        preset.automation.scene_ids.join("、")
    };
    let teammates = team_names(preset, roster, data);
    let team = if teammates.is_empty() {
        "不限".to_owned()
    } else {
        format!("{owner_name} + {}", teammates.join("、"))
    };
    format!("场景：{scenes} · 队伍：{team}")
}

fn preset_owner<'a>(roster: &'a [Character], preset: &Preset) -> Option<&'a Character> {
    roster
        .iter()
        .find(|character| identity(character) == preset.character_guid)
}

fn owner_name_for(view: &DetailView<'_>, preset: &Preset) -> String {
    preset_owner(view.roster, preset).map_or_else(
        || preset.character_name.clone(),
        |character| display_name(character, view.data),
    )
}

fn owner_from_guid(roster: &[Character], data: Option<&Data>, guid: u64) -> String {
    roster
        .iter()
        .find(|character| wear_guid(character) == Some(guid))
        .map_or_else(
            || "其他角色".to_owned(),
            |character| display_name(character, data),
        )
}

fn owner_from_location(roster: &[Character], data: Option<&Data>, location: &str) -> String {
    roster
        .iter()
        .find(|character| character.key == location)
        .map_or_else(
            || location.to_owned(),
            |character| display_name(character, data),
        )
}

fn character_icon_json(data: Option<&Data>, character: &Character) -> Value {
    json!({
        "kind": "character",
        "key": character.key,
        "configId": character.config_id,
        "rarity": character_rarity(data, &character.key),
    })
}

fn preset_set_summary(preset: &Preset, data: Option<&Data>) -> String {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for binding in &preset.slots {
        if let Some(entry) = counts
            .iter_mut()
            .find(|(set_key, _)| set_key == &binding.set_key)
        {
            entry.1 += 1;
        } else {
            counts.push((binding.set_key.clone(), 1));
        }
    }
    if counts.is_empty() {
        return "未绑定圣遗物".to_owned();
    }
    counts.sort_by(|first, second| second.1.cmp(&first.1).then_with(|| first.0.cmp(&second.0)));
    counts
        .into_iter()
        .map(|(set_key, count)| {
            let name = artifact_name(data, &set_key);
            if count >= 2 {
                format!("{name} {count} 件")
            } else {
                name
            }
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

fn slot_status_meta(status_key: &str) -> (&'static str, &'static str) {
    match status_key {
        "ready" => ("就绪", "positive"),
        "borrow" => ("从其他角色转移", "info"),
        "empty" => ("空位保留", "neutral"),
        "mismatch" => ("指纹不符", "warning"),
        "missing" => ("实例缺失", "danger"),
        _ => ("待核验", "pending"),
    }
}

struct SlotValidation {
    owner: String,
    status_key: &'static str,
    status_label: String,
    status_tone: &'static str,
}

#[expect(
    clippy::too_many_lines,
    reason = "one slot validator keeps agent and local warehouse status, owner and tone rules together"
)]
fn validate_slot(
    preset: &Preset,
    binding: &PresetSlotBinding,
    ctx: &PresetCtx<'_>,
) -> SlotValidation {
    if let Some(artifacts) = ctx.agent_artifacts {
        let Ok(guid) = binding.instance_guid.trim().parse::<u64>() else {
            return SlotValidation {
                owner: "缺失".to_owned(),
                status_key: "missing",
                status_label: slot_status_meta("missing").0.to_owned(),
                status_tone: slot_status_meta("missing").1,
            };
        };
        let Some(artifact) = artifacts.iter().find(|artifact| artifact.guid == guid) else {
            return SlotValidation {
                owner: "缺失".to_owned(),
                status_key: "missing",
                status_label: slot_status_meta("missing").0.to_owned(),
                status_tone: slot_status_meta("missing").1,
            };
        };
        let owner = artifact
            .equipped_by
            .map(|owner_guid| owner_from_guid(ctx.view.roster, ctx.view.data, owner_guid));
        if artifact.fingerprint != binding.expected_fingerprint() {
            return SlotValidation {
                owner: owner.unwrap_or_else(|| "未装备".to_owned()),
                status_key: "mismatch",
                status_label: slot_status_meta("mismatch").0.to_owned(),
                status_tone: slot_status_meta("mismatch").1,
            };
        }
        if let Some(owner_guid) = artifact.equipped_by {
            let owned_by_target = preset_owner(ctx.view.roster, preset)
                .and_then(wear_guid)
                .is_some_and(|target| target == owner_guid);
            let owner_name = owner_from_guid(ctx.view.roster, ctx.view.data, owner_guid);
            if owned_by_target {
                return SlotValidation {
                    owner: owner_name,
                    status_key: "ready",
                    status_label: slot_status_meta("ready").0.to_owned(),
                    status_tone: slot_status_meta("ready").1,
                };
            }
            return SlotValidation {
                owner: owner_name.clone(),
                status_key: "borrow",
                status_label: format!("从{owner_name}转移"),
                status_tone: slot_status_meta("borrow").1,
            };
        }
        return SlotValidation {
            owner: "未装备".to_owned(),
            status_key: "ready",
            status_label: slot_status_meta("ready").0.to_owned(),
            status_tone: slot_status_meta("ready").1,
        };
    }
    if ctx.warehouse.is_empty() {
        return SlotValidation {
            owner: "未知".to_owned(),
            status_key: "pending",
            status_label: slot_status_meta("pending").0.to_owned(),
            status_tone: slot_status_meta("pending").1,
        };
    }
    let Some(artifact) = ctx
        .warehouse
        .iter()
        .find(|artifact| artifact.instance_guid == binding.instance_guid)
    else {
        return SlotValidation {
            owner: "缺失".to_owned(),
            status_key: "missing",
            status_label: slot_status_meta("missing").0.to_owned(),
            status_tone: slot_status_meta("missing").1,
        };
    };
    let location = artifact.location.as_deref();
    let owner =
        location.map(|location| owner_from_location(ctx.view.roster, ctx.view.data, location));
    if artifact.set_key != binding.set_key || artifact.main_stat_key != binding.main_stat_key {
        return SlotValidation {
            owner: owner.unwrap_or_else(|| "未装备".to_owned()),
            status_key: "mismatch",
            status_label: slot_status_meta("mismatch").0.to_owned(),
            status_tone: slot_status_meta("mismatch").1,
        };
    }
    if let Some(location) = location {
        let owned_by_target = preset_owner(ctx.view.roster, preset)
            .is_some_and(|character| character.key == location);
        let owner_name = owner_from_location(ctx.view.roster, ctx.view.data, location);
        if owned_by_target {
            return SlotValidation {
                owner: owner_name,
                status_key: "ready",
                status_label: slot_status_meta("ready").0.to_owned(),
                status_tone: slot_status_meta("ready").1,
            };
        }
        return SlotValidation {
            owner: owner_name.clone(),
            status_key: "borrow",
            status_label: format!("从{owner_name}转移"),
            status_tone: slot_status_meta("borrow").1,
        };
    }
    SlotValidation {
        owner: "未装备".to_owned(),
        status_key: "ready",
        status_label: slot_status_meta("ready").0.to_owned(),
        status_tone: slot_status_meta("ready").1,
    }
}

fn slot_rows_json(preset: &Preset, ctx: &PresetCtx<'_>) -> Vec<Value> {
    Slot::ALL
        .into_iter()
        .map(|slot| {
            let test_id = format!("profile-preset-slot-{}", slot.key());
            let Some(binding) = preset.slot(slot) else {
                return json!({
                    "slotKey": slot.key(),
                    "label": slot.label(),
                    "testId": test_id,
                    "icon": {
                        "kind": "artifact",
                        "setKey": "",
                        "slot": slot.key(),
                        "rarity": 3,
                    },
                    "iconTestId": format!("profile-preset-slot-icon-{}", slot.key()),
                    "setKey": Value::Null,
                    "setName": "空位",
                    "level": Value::Null,
                    "levelLabel": Value::Null,
                    "mainStatKey": Value::Null,
                    "mainStatLabel": "—",
                    "owner": "—",
                    "statusKey": "empty",
                    "statusLabel": "空位保留",
                    "statusTone": "neutral",
                    "statusTestId": format!("profile-preset-slot-status-{}", slot.key()),
                });
            };
            let validation = validate_slot(preset, binding, ctx);
            json!({
                "slotKey": slot.key(),
                "label": slot.label(),
                "testId": test_id,
                "icon": {
                    "kind": "artifact",
                    "setKey": binding.set_key,
                    "slot": slot.key(),
                    "rarity": binding.rarity,
                },
                "iconTestId": format!("profile-preset-slot-icon-{}", slot.key()),
                "setKey": binding.set_key,
                "setName": artifact_name(ctx.view.data, &binding.set_key),
                "level": binding.level,
                "levelLabel": format!("+{}", binding.level),
                "mainStatKey": binding.main_stat_key,
                "mainStatLabel": stat_label(&binding.main_stat_key),
                "owner": validation.owner,
                "statusKey": validation.status_key,
                "statusLabel": validation.status_label,
                "statusTone": validation.status_tone,
                "statusTestId": format!("profile-preset-slot-status-{}", slot.key()),
            })
        })
        .collect()
}

fn slot_editor_owner(
    binding: &PresetSlotBinding,
    owner: &Character,
    ctx_roster: &[Character],
    data: Option<&Data>,
    warehouse: &[ArtifactEntry],
    agent_artifacts: Option<&[AgentArtifact]>,
) -> String {
    if let Some(artifacts) = agent_artifacts
        && let Ok(guid) = binding.instance_guid.trim().parse::<u64>()
        && let Some(artifact) = artifacts.iter().find(|artifact| artifact.guid == guid)
    {
        return artifact.equipped_by.map_or_else(
            || "未装备".to_owned(),
            |owner_guid| owner_from_guid(ctx_roster, data, owner_guid),
        );
    }
    if let Some(artifact) = warehouse
        .iter()
        .find(|artifact| artifact.instance_guid == binding.instance_guid)
    {
        return artifact.location.as_deref().map_or_else(
            || "未装备".to_owned(),
            |location| owner_from_location(ctx_roster, data, location),
        );
    }
    display_name(owner, data)
}

fn result_json(index: usize, preset: &Preset) -> Value {
    let Some(result) = preset.result.as_ref() else {
        return Value::Null;
    };
    let slot_rows = Slot::ALL
        .into_iter()
        .map(|slot| {
            let detail = result
                .slots
                .iter()
                .find(|result| result.slot == slot)
                .map_or_else(
                    || "无结果".to_owned(),
                    |result| {
                        if result.detail.trim().is_empty() {
                            result.status.label().to_owned()
                        } else {
                            result.detail.clone()
                        }
                    },
                );
            json!({
                "slotKey": slot.key(),
                "testId": format!(
                    "profile-character-detail-preset-{index}-result-slot-{}",
                    slot.key()
                ),
                "text": format!("{}：{detail}", slot.label()),
            })
        })
        .collect::<Vec<_>>();
    let affected = if result.affected_characters.is_empty() {
        Value::Null
    } else {
        json!({
            "testId": format!("profile-character-detail-preset-{index}-result-affected"),
            "text": format!(
                "受影响角色：{}",
                result.affected_characters.join("、")
            ),
        })
    };
    let conflicts = if !result.conflicts.is_empty() {
        Some(format!(
            "冲突：{}",
            result
                .conflicts
                .iter()
                .map(presets::PresetConflict::description)
                .collect::<Vec<_>>()
                .join("；")
        ))
    } else if result.outcome == WearOutcome::Conflict {
        Some("冲突：同组其他预设冲突，整组放弃，未写入游戏".to_owned())
    } else {
        None
    };
    json!({
        "line": format!("上次穿戴：{}", result.outcome.label()),
        "outcomeKey": result.outcome.key(),
        "testId": format!("profile-character-detail-preset-{index}-result"),
        "slots": slot_rows,
        "affected": affected,
        "conflicts": conflicts.map(|text| json!({
            "testId": format!("profile-character-detail-preset-{index}-result-conflicts"),
            "text": text,
        })),
    })
}

fn wear_picker_json(index: usize, preset: &Preset, ctx: &PresetCtx<'_>, wear: &WearState) -> Value {
    let targets = ctx
        .view
        .roster
        .iter()
        .enumerate()
        .map(|(target_index, target)| {
            let target_guid = identity(target);
            let name = display_name(target, ctx.view.data);
            let label = if target_guid == preset.character_guid {
                format!("{name}（当前角色）")
            } else {
                name
            };
            json!({
                "identity": target_guid,
                "testId": format!(
                    "profile-character-detail-preset-{index}-wear-target-{target_index}"
                ),
                "label": label,
                "selected": target_guid == wear.target_guid,
                "icon": {
                    "kind": "character",
                    "key": target.key,
                    "configId": target.config_id,
                    "rarity": character_rarity(ctx.view.data, &target.key),
                },
            })
        })
        .collect::<Vec<_>>();
    let valid = ctx
        .view
        .roster
        .iter()
        .find(|target| identity(target) == wear.target_guid)
        .is_some_and(|target| wear_guid(target).is_some());
    json!({
        "testId": format!("profile-character-detail-preset-{index}-wear-picker"),
        "titleTestId": format!(
            "profile-character-detail-preset-{index}-wear-picker-title"
        ),
        "title": "选择穿戴游戏角色",
        "targets": targets,
        "valid": valid,
        "invalidTestId": format!(
            "profile-character-detail-preset-{index}-wear-target-invalid"
        ),
        "invalidText": "游戏角色不属于当前 UID 或缺少游戏内实例编号，无法穿戴。",
        "confirmTestId": format!(
            "profile-character-detail-preset-{index}-wear-confirm"
        ),
        "confirmLabel": "确认穿戴",
        "cancelTestId": format!(
            "profile-character-detail-preset-{index}-wear-cancel"
        ),
        "cancelLabel": "取消穿戴",
    })
}

fn automation_team_json(
    index: usize,
    preset: &Preset,
    ctx: &PresetCtx<'_>,
    owner_name: &str,
) -> Value {
    let candidates = ctx
        .view
        .roster
        .iter()
        .filter(|member| identity(member) != preset.character_guid)
        .enumerate()
        .map(|(member_index, member)| {
            let member_guid = identity(member);
            let selected = preset
                .automation
                .team_members
                .iter()
                .any(|saved| saved.trim() == member_guid);
            let member_name = display_name(member, ctx.view.data);
            json!({
                "identity": member_guid,
                "selected": selected,
                "label": if selected {
                    format!("已选：{member_name}")
                } else {
                    member_name
                },
                "testId": format!(
                    "profile-character-detail-preset-{index}-team-member-{member_index}"
                ),
                "icon": {
                    "kind": "character",
                    "key": member.key,
                    "configId": member.config_id,
                    "rarity": character_rarity(ctx.view.data, &member.key),
                },
            })
        })
        .collect::<Vec<_>>();
    json!({
        "title": "队伍条件",
        "description": format!(
            "「{owner_name}」固定入队；最多再选 {} 名队友。",
            auto_wear::MAX_TEAMMATES
        ),
        "candidates": candidates,
        "emptyText": "暂无其他已拥有角色可选为队友",
        "hasMembers": !preset.automation.team_members.is_empty(),
        "clearLabel": "清空队友（不限制）",
        "clearTestId": format!(
            "profile-character-detail-preset-{index}-team-clear"
        ),
    })
}

fn automation_panel_json(
    index: usize,
    preset: &Preset,
    ctx: &PresetCtx<'_>,
    owner_name: &str,
) -> Value {
    let scene = json!({
        "title": "场景编号条件",
        "currentSceneId": ctx.current_scene_id,
        "addCurrentLabel": format!(
            "加入当前场景（{}）",
            ctx.current_scene_id.unwrap_or_default()
        ),
        "addCurrentTestId": format!(
            "profile-character-detail-preset-{index}-scene-add-current"
        ),
        "currentEmptyText": "当前代理尚未上报场景编号",
        "currentEmptyTestId": format!(
            "profile-character-detail-preset-{index}-scene-current-empty"
        ),
        "inputTestId": format!(
            "profile-character-detail-preset-{index}-scene-input"
        ),
        "inputLabel": "手动输入场景编号",
        "inputPlaceholder": "输入场景编号，如 1001",
        "addLabel": "添加场景",
        "addTestId": format!(
            "profile-character-detail-preset-{index}-scene-add"
        ),
        "chips": preset.automation.scene_ids.iter().map(|scene_id| json!({
            "sceneId": scene_id,
            "label": format!("移除 {scene_id}"),
            "testId": format!(
                "profile-character-detail-preset-{index}-scene-remove-{scene_id}"
            ),
        })).collect::<Vec<_>>(),
    });
    json!({
        "testId": format!("profile-character-detail-preset-{index}-auto-panel"),
        "scene": scene,
        "team": automation_team_json(index, preset, ctx, owner_name),
    })
}

fn preset_card_json(
    index: usize,
    preset: &Preset,
    ctx: &PresetCtx<'_>,
    shared: &Shared,
    writable: bool,
    configuring_auto: bool,
    wear: Option<&WearState>,
) -> Value {
    let owner = preset_owner(ctx.view.roster, preset);
    let owner_name = owner.map_or_else(
        || preset.character_name.clone(),
        |character| display_name(character, ctx.view.data),
    );
    let enabled = preset.automation.enabled;
    let global_auto_enabled = shared.auto_wear.is_enabled();
    let status_text = automation_status_text(enabled, writable, global_auto_enabled);
    let (gate_enabled, gate_reason) = wear_gate(ctx.status, &shared.game_proxy, ctx.view.uid);
    let team_text = team_summary(preset, &owner_name, ctx.view.roster, ctx.view.data);
    let conditions_summary =
        automation_conditions_summary(preset, &owner_name, ctx.view.roster, ctx.view.data);
    json!({
        "index": index,
        "id": preset.id,
        "testId": format!("profile-character-detail-preset-{index}"),
        "name": preset.name,
        "nameTestId": format!("profile-character-detail-preset-{index}-name"),
        "characterIdentity": preset.character_guid,
        "characterKey": owner.map_or_else(String::new, |character| character.key.clone()),
        "characterElementKey": owner
            .and_then(|character| character.element.clone())
            .unwrap_or_else(|| "none".to_owned()),
        "characterName": owner_name,
        "characterRarity": owner
            .map_or(4, |character| character_rarity(ctx.view.data, &character.key).unwrap_or(4)),
        "characterIcon": owner.map_or(Value::Null, |character| {
            character_icon_json(ctx.view.data, character)
        }),
        "setSummary": preset_set_summary(preset, ctx.view.data),
        "slotRows": slot_rows_json(preset, ctx),
        "slots": slot_summary(preset, ctx.view.data, ctx.warehouse),
        "slotsTestId": format!("profile-character-detail-preset-{index}-slots"),
        "slotIcons": preset.slots.iter().map(|binding| json!({
            "slotKey": binding.slot.key(),
            "label": binding.slot.label(),
            "icon": {
                "kind": "artifact",
                "setKey": binding.set_key,
                "slot": binding.slot.key(),
                "rarity": binding.rarity,
            },
        })).collect::<Vec<_>>(),
        "automation": {
            "statusText": status_text,
            "statusTestId": format!("profile-character-detail-preset-{index}-automation"),
            "statusLabel": if enabled { "已开启" } else { "未开启" },
            "enabled": enabled,
            "enabledLabel": if enabled { "已开启" } else { "未开启" },
            "toggleTestId": format!("profile-character-detail-preset-{index}-auto-toggle"),
            "toggleDisabled": !(enabled || writable),
            "scenesText": scene_summary(&preset.automation),
            "scenesTestId": format!("profile-character-detail-preset-{index}-auto-scenes"),
            "teamText": team_text,
            "teamTestId": format!("profile-character-detail-preset-{index}-auto-team"),
            "summaryText": conditions_summary,
            "summaryTestId": format!("profile-character-detail-preset-{index}-auto-summary"),
            "globalEnabled": global_auto_enabled,
            "globalHint": if global_auto_enabled { Value::Null } else { json!("等待首页全局总开关开启") },
            "globalHintTestId": format!("profile-character-detail-preset-{index}-auto-global-hint"),
            "configLabel": if configuring_auto { "收起自动条件" } else { "配置自动条件" },
            "configTestId": format!("profile-character-detail-preset-{index}-auto-config"),
            "configOpen": configuring_auto && writable,
            "panel": if configuring_auto && writable {
                automation_panel_json(index, preset, ctx, &owner_name)
            } else {
                Value::Null
            },
        },
        "result": result_json(index, preset),
        "gateEnabled": gate_enabled,
        "wearTestId": format!("profile-character-detail-preset-{index}-wear"),
        "wearLabel": "一键穿戴",
        "wearDisabledTestId": format!(
            "profile-character-detail-preset-{index}-wear-disabled"
        ),
        "wearDisabledText": format!("穿戴不可用：{gate_reason}"),
        "wearPicker": wear.map(|wear| wear_picker_json(index, preset, ctx, wear)),
        "canEdit": writable,
        "editTestId": format!("profile-character-detail-preset-{index}-edit"),
        "editLabel": "编辑预设",
        "deleteTestId": format!("profile-character-detail-preset-{index}-delete"),
        "deleteLabel": "删除",
    })
}

fn delete_dialog_json(view: &DetailView<'_>, preset: &Preset) -> Value {
    let character_name = owner_name_for(view, preset);
    let preset_name = preset.name.clone();
    json!({
        "presetId": preset.id,
        "title": format!("删除预设「{preset_name}」？"),
        "description": format!(
            "UID {} · 角色 {character_name} · 预设「{preset_name}」。删除后无法恢复，该角色的其他预设与圣遗物仓库记录会保留。",
            view.uid
        ),
        "cancelLabel": "取消",
        "confirmLabel": "确认删除",
        "dialogTestId": "profile-preset-delete-dialog",
        "cancelTestId": "profile-preset-delete-cancel",
        "confirmTestId": "profile-preset-delete-confirm",
    })
}

fn substat_summary(artifact: &ArtifactEntry) -> String {
    if artifact.substats.is_empty() {
        return "无".to_owned();
    }
    artifact
        .substats
        .iter()
        .map(|stat| format!("{} +{}", stat_label(&stat.key), stat.value))
        .collect::<Vec<_>>()
        .join("、")
}

fn filtered_artifacts<'a>(
    warehouse: &'a [ArtifactEntry],
    picker: &PickerState,
) -> Vec<&'a ArtifactEntry> {
    let mut artifacts: Vec<&ArtifactEntry> = warehouse
        .iter()
        .filter(|artifact| artifact.slot_key == picker.slot.key())
        .filter(|artifact| {
            picker
                .set_key
                .as_deref()
                .is_none_or(|set_key| artifact.set_key == set_key)
        })
        .collect();
    artifacts.sort_by(|first, second| {
        let by_level = if picker.descending {
            second.level.cmp(&first.level)
        } else {
            first.level.cmp(&second.level)
        };
        by_level
            .then_with(|| second.rarity.cmp(&first.rarity))
            .then_with(|| first.set_key.cmp(&second.set_key))
            .then_with(|| first.instance_guid.cmp(&second.instance_guid))
    });
    artifacts
}

fn picker_json(
    view: &DetailView<'_>,
    warehouse: &[ArtifactEntry],
    state: &EditorState,
    picker: &PickerState,
) -> Value {
    let slot = picker.slot;
    let set_keys: BTreeSet<&str> = warehouse
        .iter()
        .filter(|artifact| artifact.slot_key == slot.key())
        .map(|artifact| artifact.set_key.as_str())
        .collect();
    let artifacts = filtered_artifacts(warehouse, picker);
    let current_guid = state
        .slots
        .get(&slot)
        .map(|binding| binding.instance_guid.as_str());
    let mut filters = vec![json!({
        "setKey": Value::Null,
        "label": "全部套装",
        "active": picker.set_key.is_none(),
        "testId": "profile-preset-picker-filter-all",
    })];
    for (index, set_key) in set_keys.iter().enumerate() {
        filters.push(json!({
            "setKey": set_key,
            "label": artifact_name(view.data, set_key),
            "active": picker.set_key.as_deref() == Some(*set_key),
            "testId": format!("profile-preset-picker-filter-{index}"),
        }));
    }
    let rows = artifacts
        .iter()
        .enumerate()
        .map(|(index, artifact)| {
            let set_name = artifact_name(view.data, &artifact.set_key);
            let main_stat = stat_label(&artifact.main_stat_key);
            let summary = format!("{set_name} · +{} · 主词条：{main_stat}", artifact.level);
            let substats = format!("副词条：{}", substat_summary(artifact));
            let selected = current_guid == Some(artifact.instance_guid.as_str());
            json!({
                "index": index,
                "containerTestId": format!("profile-preset-picker-artifact-{index}"),
                "summaryTestId": format!("profile-preset-picker-artifact-{index}-summary"),
                "summary": summary,
                "setName": set_name,
                "level": artifact.level,
                "levelLabel": format!("+{}", artifact.level),
                "mainStatLabel": main_stat,
                "substatsLabel": substats,
                "rarity": artifact.rarity,
                "icon": {
                    "kind": "artifact",
                    "setKey": artifact.set_key,
                    "slot": slot.key(),
                    "rarity": artifact.rarity,
                },
                "selectTestId": format!("profile-preset-picker-artifact-{index}-select"),
                "selectLabel": if selected { "已选择" } else { "选择" },
                "selected": selected,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "testId": "profile-preset-picker",
        "titleTestId": "profile-preset-picker-title",
        "title": format!("仓库候选：{}", slot.label()),
        "slotKey": slot.key(),
        "filters": filters,
        "sortTestId": "profile-preset-picker-sort",
        "sortLabel": if picker.descending {
            "等级：从高到低"
        } else {
            "等级：从低到高"
        },
        "closeTestId": "profile-preset-picker-close",
        "closeLabel": "关闭仓库选择",
        "listTestId": "profile-preset-picker-list",
        "listText": if rows.is_empty() {
            "该部位暂无可用圣遗物".to_owned()
        } else {
            format!("共 {} 件可用圣遗物", rows.len())
        },
        "artifacts": rows,
    })
}

fn editor_json(
    view: &DetailView<'_>,
    warehouse: &[ArtifactEntry],
    state: &EditorState,
    name: &str,
    agent_artifacts: Option<&[AgentArtifact]>,
) -> Value {
    let owner = view
        .roster
        .iter()
        .find(|character| identity(character) == state.character_guid)
        .unwrap_or(view.character);
    let owner_name = display_name(owner, view.data);
    let action = if state.preset_id.is_some() {
        "编辑圣遗物预设"
    } else {
        "新建圣遗物预设"
    };
    let title = format!("{action} · {owner_name}");
    let slots = Slot::ALL
        .into_iter()
        .map(|slot| {
            let test_id = format!("profile-preset-editor-slot-{}", slot.key());
            let binding = state.slots.get(&slot);
            let (summary, selected, icon, level) = binding.map_or_else(
                || {
                    (
                        format!("{} · 空位", slot.label()),
                        "未绑定圣遗物".to_owned(),
                        Value::Null,
                        Value::Null,
                    )
                },
                |binding| {
                    let owner_label = slot_editor_owner(
                        binding,
                        owner,
                        view.roster,
                        view.data,
                        warehouse,
                        agent_artifacts,
                    );
                    (
                        format!(
                            "{} · {}",
                            slot.label(),
                            artifact_name(view.data, &binding.set_key)
                        ),
                        format!(
                            "{} · 归属：{owner_label}",
                            stat_label(&binding.main_stat_key)
                        ),
                        json!({
                            "kind": "artifact",
                            "setKey": binding.set_key,
                            "slot": slot.key(),
                            "rarity": binding.rarity,
                        }),
                        json!(binding.level),
                    )
                },
            );
            json!({
                "slotKey": slot.key(),
                "label": slot.label(),
                "testId": test_id,
                "active": slot == state.active_slot,
                "summaryTestId": format!("{test_id}-summary"),
                "summary": summary,
                "selectedTestId": format!("{test_id}-selected"),
                "selected": selected,
                "icon": icon,
                "level": level,
                "warehouseTestId": format!("profile-preset-editor-warehouse-{}", slot.key()),
                "warehouseLabel": "替换",
                "currentTestId": format!("profile-preset-editor-current-{}", slot.key()),
                "currentLabel": "填入当前",
                "clearTestId": format!("profile-preset-editor-clear-{}", slot.key()),
                "clearLabel": "设为空位",
            })
        })
        .collect::<Vec<_>>();
    let active_slot = state
        .picker
        .as_ref()
        .map_or(state.active_slot, |picker| picker.slot);
    let picker = state
        .picker
        .as_ref()
        .map(|picker| picker_json(view, warehouse, state, picker));
    json!({
        "title": title,
        "characterName": owner_name,
        "characterIcon": character_icon_json(view.data, owner),
        "activeSlotKey": active_slot.key(),
        "activeSlotLabel": active_slot.label(),
        "nameLabel": "预设名称",
        "namePlaceholder": "例如：深渊输出",
        "nameTestId": "profile-preset-editor-name",
        "name": name,
        "slots": slots,
        "saveTestId": "profile-preset-editor-save",
        "saveLabel": "保存预设",
        "cancelTestId": "profile-preset-editor-cancel",
        "cancelLabel": "取消编辑",
        "picker": picker,
    })
}

impl ProfileBridge {
    fn open_create(&self, character_guid: &str, character_key: &str) {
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
        *self.0.editor.borrow_mut() = None;
        self.0.name.borrow_mut().clear();
        *self.0.error.borrow_mut() = None;
        *self.0.confirm_delete.borrow_mut() = None;
        *self.0.wear.borrow_mut() = None;
    }

    fn update_editor(&self, change: impl FnOnce(&mut EditorState)) {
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
    BRIDGE.with(|slot| slot.borrow().clone())
}

fn planner_context(bridge: &ProfileBridge) -> Result<(String, LocalDb), String> {
    let uid = bridge
        .0
        .profile
        .get_untracked()
        .active_uid
        .clone()
        .ok_or_else(|| "尚未选择游戏 UID".to_owned())?;
    let db = bridge
        .0
        .db
        .as_ref()
        .ok()
        .cloned()
        .ok_or_else(|| "本机数据暂不可用".to_owned())?;
    Ok((uid, db))
}

fn current_snapshot() -> Value {
    current_bridge().map_or_else(empty_snapshot, |bridge| bridge.snapshot())
}

fn cached_current_snapshot() -> Value {
    current_bridge().map_or_else(empty_snapshot, |bridge| {
        bridge.cached_snapshot().unwrap_or_else(empty_snapshot)
    })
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

fn with_bridge(change: impl FnOnce(&ProfileBridge)) -> Value {
    let Some(bridge) = current_bridge() else {
        return empty_snapshot();
    };
    change(&bridge);
    bridge.snapshot()
}

/// Installs the effect that forwards external profile changes to the TSX listener.
pub(crate) fn mount_notifications() {
    let last = stored(Option::<Value>::None);
    effect(move || {
        let listener = LISTENER.with(|slot| slot.borrow().listener.clone());
        let Some(bridge) = current_bridge() else {
            return;
        };
        let snapshot = bridge.snapshot();
        let changed = last.with(|previous| {
            if previous.as_ref() == Some(&snapshot) {
                false
            } else {
                *previous = Some(snapshot.clone());
                true
            }
        });
        if changed && let Some(listener) = listener {
            listener.post(snapshot);
        }
    });
}

struct ProfileIconTarget {
    cache: ImageCache,
    url: String,
    placeholder: Placeholder,
}

fn resolve_profile_icon(request: &Value) -> Result<ProfileIconTarget, &'static str> {
    let bridge = current_bridge().ok_or("unavailable")?;
    let encyclopedia = bridge.0.encyclopedia.as_ref().ok_or("unavailable")?.clone();
    let data = encyclopedia.data().map_err(|_| "unavailable")?;
    let cache = bridge.0.image_cache.as_ref().ok_or("unavailable")?.clone();
    let Some((url, placeholder)) = resolve_profile_icon_asset(&data, request) else {
        let is_gacha = request.get("kind").and_then(Value::as_str) == Some("gacha");
        return Err(if is_gacha {
            "splash_unavailable"
        } else {
            "unresolved"
        });
    };
    Ok(ProfileIconTarget {
        cache,
        url,
        placeholder,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one icon resolver keeps every profile icon kind together"
)]
fn resolve_profile_icon_asset(data: &Data, request: &Value) -> Option<(String, Placeholder)> {
    let kind = request
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let (url, placeholder) = match kind {
        "character" => {
            let key = request.get("key").and_then(Value::as_str)?;
            let entry = data
                .by_good_key(key)
                .filter(|entry| entry.category() == EncyclopediaCategory::Characters)?;
            let config_id = request.get("configId").and_then(Value::as_str);
            let url = crate::item_icon::character_icon_url(data, entry, config_id)?;
            let placeholder = crate::item_icon::placeholder_for_entry(data, entry);
            (url, placeholder)
        }
        "gacha" => {
            let key = request.get("key").and_then(Value::as_str)?;
            let entry = data
                .by_good_key(key)
                .filter(|entry| entry.category() == EncyclopediaCategory::Characters)?;
            let config_id = request.get("configId").and_then(Value::as_str);
            let url = crate::item_icon::gacha_icon_url(data, entry, config_id)?;
            let placeholder = crate::item_icon::placeholder_for_entry(data, entry);
            (url, placeholder)
        }
        "weapon" => {
            let key = request.get("key").and_then(Value::as_str)?;
            let entry =
                crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Weapons, key)?;
            let url = crate::item_icon::entry_icon_url(data, entry)?;
            let placeholder = crate::item_icon::placeholder_for_entry(data, entry);
            (url, placeholder)
        }
        "item" => {
            let key = request.get("key").and_then(Value::as_str)?;
            let entry =
                crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Materials, key)?;
            let url = crate::item_icon::entry_icon_url(data, entry)?;
            let placeholder = crate::item_icon::placeholder_for_entry(data, entry);
            (url, placeholder)
        }
        "skill" | "passive" | "constellation" => {
            use crate::item_icon::{AbilityKind, AbilitySlot};

            let key = request.get("key").and_then(Value::as_str)?;
            let entry =
                crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Characters, key)?;
            let character = data.character(entry)?;
            let element = request.get("element").and_then(Value::as_str);
            let depot = data_skill_depot(character, element)?;
            let (ability, icon_name) = match kind {
                "skill" => match request.get("slot").and_then(Value::as_str) {
                    Some("normalAttack") => (
                        AbilityKind::Skill(AbilitySlot::NormalAttack),
                        depot.normal_attack.icon_name.as_str(),
                    ),
                    Some("elementalSkill") => (
                        AbilityKind::Skill(AbilitySlot::ElementalSkill),
                        depot.elemental_skill.icon_name.as_str(),
                    ),
                    Some("elementalBurst") => (
                        AbilityKind::Skill(AbilitySlot::ElementalBurst),
                        depot.elemental_burst.icon_name.as_str(),
                    ),
                    _ => return None,
                },
                "passive" => {
                    let index = request
                        .get("index")
                        .and_then(Value::as_str)
                        .and_then(|value| value.parse::<usize>().ok())?;
                    let passive = depot.passives.get(index)?;
                    (AbilityKind::Passive(index), passive.icon_name.as_str())
                }
                _ => {
                    let level = request.get("level").and_then(Value::as_u64).or_else(|| {
                        request.get("index").and_then(|value| {
                            value.as_u64().or_else(|| {
                                value.as_str().and_then(|text| text.parse::<u64>().ok())
                            })
                        })
                    })?;
                    let level = u8::try_from(level).ok()?;
                    let constellation =
                        depot.constellations.iter().find(|row| row.level == level)?;
                    (
                        AbilityKind::Constellation(level),
                        constellation.icon_name.as_str(),
                    )
                }
            };
            let url = crate::item_icon::ability_icon_url_by_kind(
                data,
                entry,
                ability,
                icon_name,
                request.get("configId").and_then(Value::as_str),
                element,
            )?;
            let rarity = request
                .get("rarity")
                .and_then(Value::as_u64)
                .and_then(|value| u8::try_from(value).ok())
                .unwrap_or(5);
            let placeholder = Placeholder::new(ImageCategory::Character).with_rarity(rarity);
            (url, placeholder)
        }
        "artifact" => {
            let set_key = request.get("setKey").and_then(Value::as_str)?;
            let slot = request.get("slot").and_then(Value::as_str)?;
            let rarity = request
                .get("rarity")
                .and_then(Value::as_u64)
                .and_then(|value| u8::try_from(value).ok())
                .unwrap_or(5);
            let entry = crate::item_icon::resolve_item_entry(
                data,
                EncyclopediaCategory::ArtifactSets,
                set_key,
            );
            let placeholder = entry.map_or_else(
                || Placeholder::new(ImageCategory::Artifact).with_rarity(rarity),
                |entry| crate::item_icon::placeholder_for_entry(data, entry),
            );
            let url = entry.and_then(|entry| {
                crate::item_icon::entry_icon_url_for_slot(data, entry, Some(slot))
            })?;
            (url, placeholder)
        }
        _ => return None,
    };
    Some((url, placeholder))
}

fn profile_icon_outcome_json(outcome: ImageOutcome) -> Value {
    match outcome {
        ImageOutcome::Cached(path) => json!({
            "status": "ready",
            "path": path.to_string_lossy().into_owned(),
            "reason": Value::Null,
        }),
        ImageOutcome::Placeholder { failure, .. } => json!({
            "status": "failed",
            "path": Value::Null,
            "reason": failure.code(),
        }),
    }
}

fn profile_icon_missing_json(reason: &'static str) -> Value {
    json!({
        "status": "missing",
        "path": Value::Null,
        "reason": reason,
    })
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
    /// Subscribes to profile changes and returns the subscription token with the cached snapshot.
    pub(crate) fn subscribe(listener: Callback<Value>) -> Value {
        let token = NEXT_TOKEN.with(|next| {
            let token = next.get();
            next.set(token.wrapping_add(1).max(1));
            token
        });
        LISTENER.with(|slot| {
            *slot.borrow_mut() = ListenerSlot {
                token,
                listener: Some(listener),
            };
        });
        json!({
            "token": token,
            "snapshot": cached_current_snapshot(),
        })
    }

    /// Releases the listener registered under `token`.
    pub(crate) fn unsubscribe(token: u32) {
        LISTENER.with(|slot| {
            let mut current = slot.borrow_mut();
            if current.token == token {
                *current = ListenerSlot::default();
            }
        });
    }

    /// Loads one official character or artifact icon and returns its status.
    pub(crate) async fn icon(request: Value) -> Value {
        match resolve_profile_icon(&request) {
            Ok(target) => {
                profile_icon_outcome_json(target.cache.load(&target.url, target.placeholder).await)
            }
            Err(reason) => profile_icon_missing_json(reason),
        }
    }

    /// Selects one roster character and opens its detail view.
    pub(crate) fn select_character(identity: String, _cx: &mut ModuleCx) -> Value {
        #[cfg(all(any(test, feature = "fixture"), target_os = "windows"))]
        let started = std::time::Instant::now();
        let snapshot = with_bridge(|bridge| {
            *bridge.0.selected.borrow_mut() = Some(identity);
        });
        #[cfg(all(any(test, feature = "fixture"), target_os = "windows"))]
        perf_metrics::record_select_duration(started.elapsed());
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

    /// Adds one roster character's default build template as a saved target.
    pub(crate) fn planner_add_target(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let data = bridge
                .0
                .encyclopedia
                .as_ref()
                .and_then(|encyclopedia| encyclopedia.data().ok());
            let identity = request
                .get("identity")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let result = crate::planner::add_target(&db, &uid, data.as_deref(), identity);
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                true,
            );
        })
    }

    /// Validates and saves one edited build target.
    pub(crate) fn planner_update_target(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let result = crate::planner::update_target(&db, &uid, &request);
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                true,
            );
        })
    }

    /// Enables or disables one build target for optimization runs.
    pub(crate) fn planner_set_target_enabled(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let target_id = request
                .get("targetId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let enabled = request
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let result = crate::planner::set_target_enabled(&db, &uid, target_id, enabled);
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                true,
            );
        })
    }

    /// Moves one target up or down in priority order.
    pub(crate) fn planner_move_target(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let target_id = request
                .get("targetId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let direction = request
                .get("direction")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let result = crate::planner::move_target(&db, &uid, target_id, direction);
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                true,
            );
        })
    }

    /// Deletes one test-free build target after UI confirmation.
    pub(crate) fn planner_delete_target(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let target_id = request
                .get("targetId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let result = crate::planner::delete_target(&db, &uid, target_id);
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                true,
            );
        })
    }

    /// Adds one simultaneous-use scenario.
    pub(crate) fn planner_add_scenario(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let result = crate::planner::add_scenario(&db, &uid, &request);
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                true,
            );
        })
    }

    /// Updates one simultaneous-use scenario's name and policy.
    pub(crate) fn planner_update_scenario(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let result = crate::planner::update_scenario(&db, &uid, &request);
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                true,
            );
        })
    }

    /// Deletes one simultaneous-use scenario.
    pub(crate) fn planner_delete_scenario(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let scenario_id = request
                .get("scenarioId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let result = crate::planner::delete_scenario(&db, &uid, scenario_id);
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                true,
            );
        })
    }

    /// Saves one solved build as an offline preset or opens overwrite confirmation.
    pub(crate) fn planner_save_preset(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let data = bridge
                .0
                .encyclopedia
                .as_ref()
                .and_then(|encyclopedia| encyclopedia.data().ok());
            let result = {
                let mut planner = bridge.0.planner.borrow_mut();
                crate::planner::save_preset(&db, &mut planner, &uid, data.as_deref(), &request)
            };
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                false,
            );
            bridge.0.auto_wear.notify_preset_automation_changed();
        })
    }

    /// Confirms and writes the pending preset save or overwrite.
    pub(crate) fn planner_save_preset_confirm(_cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let result = {
                let mut planner = bridge.0.planner.borrow_mut();
                crate::planner::confirm_save(&db, &mut planner, &uid)
            };
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                false,
            );
            bridge.0.auto_wear.notify_preset_automation_changed();
        })
    }

    /// Dismisses the pending preset save confirmation.
    pub(crate) fn planner_save_preset_cancel(_cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            crate::planner::cancel_save(&mut bridge.0.planner.borrow_mut());
        })
    }

    /// Requests cooperative cancellation of the running background optimization.
    pub(crate) fn planner_cancel(_cx: &mut ModuleCx) -> Value {
        if let Some(bridge) = current_bridge() {
            bridge.0.planner.borrow().request_cancel();
        }
        current_snapshot()
    }

    /// Requests cancellation of the running long-horizon resource comparison.
    pub(crate) fn planner_resource_cancel(_cx: &mut ModuleCx) -> Value {
        if let Some(bridge) = current_bridge() {
            bridge.0.planner.borrow().request_resource_cancel();
        }
        current_snapshot()
    }

    /// Reads lightweight progress for the active long-horizon comparison.
    pub(crate) fn planner_resource_progress(_cx: &mut ModuleCx) -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({ "active": false, "progress": 0.0 });
        };
        crate::planner::resource_progress_json(&bridge.0.planner.borrow())
    }

    /// Recomputes immediate elixir and dust recommendations for one target.
    pub(crate) fn planner_resource_refresh(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    if let Some(uid) = bridge.0.profile.get_untracked().active_uid {
                        crate::planner::store_resource_error(
                            &mut bridge.0.planner.borrow_mut(),
                            &uid,
                            error,
                        );
                    } else {
                        crate::planner::apply_action_result(
                            &mut bridge.0.planner.borrow_mut(),
                            None,
                            Err(error),
                            false,
                        );
                    }
                    return;
                }
            };
            let result = crate::planner::refresh_resource(
                &db,
                &mut bridge.0.planner.borrow_mut(),
                &uid,
                &request,
            );
            if let Err(error) = result {
                crate::planner::store_resource_error(
                    &mut bridge.0.planner.borrow_mut(),
                    &uid,
                    error,
                );
            }
        })
    }

    /// Saves resource budgets, progress calibration and farming assumptions.
    pub(crate) fn planner_resource_save(request: Value, _cx: &mut ModuleCx) -> Value {
        with_bridge(|bridge| {
            bridge.invalidate_planner();
            let context = planner_context(bridge);
            let (uid, db) = match context {
                Ok(value) => value,
                Err(error) => {
                    if let Some(uid) = bridge.0.profile.get_untracked().active_uid {
                        crate::planner::store_resource_error(
                            &mut bridge.0.planner.borrow_mut(),
                            &uid,
                            error.clone(),
                        );
                    }
                    crate::planner::apply_action_result(
                        &mut bridge.0.planner.borrow_mut(),
                        None,
                        Err(error),
                        false,
                    );
                    return;
                }
            };
            let result = crate::planner::save_resource(
                &db,
                &mut bridge.0.planner.borrow_mut(),
                &uid,
                &request,
            );
            if let Err(error) = &result {
                crate::planner::store_resource_error(
                    &mut bridge.0.planner.borrow_mut(),
                    &uid,
                    error.clone(),
                );
            }
            crate::planner::apply_action_result(
                &mut bridge.0.planner.borrow_mut(),
                Some(&uid),
                result,
                false,
            );
        })
    }

    /// Runs the H-day natural farming comparison off the UI thread.
    pub(crate) async fn planner_resource_long(request: Value) -> Value {
        let Some(bridge) = current_bridge() else {
            return crate::planner::empty_snapshot_json();
        };
        bridge.invalidate_planner();
        let Some(uid) = bridge.0.profile.get_untracked().active_uid.clone() else {
            return bridge.snapshot();
        };
        let Some(db) = bridge.0.db.as_ref().ok().cloned() else {
            crate::planner::store_resource_long_error(
                &mut bridge.0.planner.borrow_mut(),
                &uid,
                "本机数据暂不可用".to_owned(),
            );
            return bridge.snapshot();
        };
        let target_id = request
            .get("targetId")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let long_request = match crate::planner::prepare_resource_long(
            &db,
            &mut bridge.0.planner.borrow_mut(),
            &uid,
            &request,
        ) {
            Ok(long_request) => long_request,
            Err(error) => {
                crate::planner::store_resource_long_error(
                    &mut bridge.0.planner.borrow_mut(),
                    &uid,
                    error,
                );
                return bridge.snapshot();
            }
        };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let progress = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        crate::planner::begin_resource_long(
            &mut bridge.0.planner.borrow_mut(),
            &uid,
            target_id.as_deref(),
            std::sync::Arc::clone(&cancel),
            std::sync::Arc::clone(&progress),
        );
        let crate::planner::ResourceLongRequest {
            uid: run_uid,
            inventory,
            target,
            farm,
        } = long_request;
        let progress_atomic = std::sync::Arc::clone(&progress);
        let cancel_control = std::sync::Arc::clone(&cancel);
        let result = crate::planner::run_blocking(move || {
            let engine =
                ResourceEngine::baseline().map_err(|error| format!("无法载入评分表：{error}"))?;
            let callback = move |event: FarmProgress| {
                progress_atomic.store(event.fraction.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
            };
            let control = FarmControl::new()
                .with_cancel(cancel_control.as_ref())
                .with_progress(&callback);
            engine
                .farm_plan(&inventory, &target, &farm, &control)
                .map_err(|error| format!("长期刷本对照失败：{error}"))
        })
        .await;
        bridge.invalidate_planner();
        let current_uid = bridge.0.profile.get_untracked().active_uid.clone();
        if current_uid.as_deref() != Some(run_uid.as_str()) {
            return bridge.snapshot();
        }
        let mut planner = bridge.0.planner.borrow_mut();
        match result {
            Ok(Ok(plan)) => {
                crate::planner::store_resource_long(&mut planner, &run_uid, plan);
            }
            Ok(Err(error)) | Err(error) => {
                crate::planner::store_resource_long_error(&mut planner, &run_uid, error);
            }
        }
        drop(planner);
        bridge.snapshot()
    }

    /// Runs the multi-demand optimizer and waterfall evaluation off the UI thread.
    pub(crate) async fn planner_run(request: Value) -> Value {
        let Some(bridge) = current_bridge() else {
            return crate::planner::empty_snapshot_json();
        };
        bridge.invalidate_planner();
        let Some(uid) = bridge.0.profile.get_untracked().active_uid.clone() else {
            return bridge.snapshot();
        };
        let Some(db) = bridge.0.db.as_ref().ok().cloned() else {
            let mut planner = bridge.0.planner.borrow_mut();
            crate::planner::store_run_error(&mut planner, &uid, "本机数据暂不可用".to_owned());
            drop(planner);
            return bridge.snapshot();
        };
        let run_request = match crate::planner::prepare_run(&db, &uid, &request) {
            Ok(request) => request,
            Err(error) => {
                let mut planner = bridge.0.planner.borrow_mut();
                crate::planner::store_run_error(&mut planner, &uid, error);
                drop(planner);
                return bridge.snapshot();
            }
        };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        crate::planner::begin_run(
            &mut bridge.0.planner.borrow_mut(),
            &uid,
            std::sync::Arc::clone(&cancel),
        );
        let crate::planner::RunRequest {
            uid: run_uid,
            inventory,
            targets,
            scenarios,
            policy,
            objective,
            artifact_levels,
        } = run_request;
        let result = crate::planner::run_blocking(move || {
            crate::planner::evaluate_blocking(
                &inventory, &targets, &scenarios, policy, objective, &cancel,
            )
        })
        .await;
        bridge.invalidate_planner();
        let current_uid = bridge.0.profile.get_untracked().active_uid.clone();
        let mut planner = bridge.0.planner.borrow_mut();
        if current_uid.as_deref() != Some(run_uid.as_str()) {
            drop(planner);
            return bridge.snapshot();
        }
        match result {
            Ok(Ok(evaluation)) => {
                crate::planner::store_run(&mut planner, &run_uid, artifact_levels, evaluation);
            }
            Ok(Err(error)) | Err(error) => {
                crate::planner::store_run_error(&mut planner, &run_uid, error);
            }
        }
        drop(planner);
        bridge.snapshot()
    }

    /// Projects the full growth dashboard for the active UID and plan kinds.
    pub(crate) fn growth_dashboard(uid: String) -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        if uid.trim().is_empty() {
            return json!({ "ok": true, "uid": null, "plans": { "character": [], "weapon": [] }, "summary": { "rows": [] }, "upgradeable": [], "today": { "weekday": 0, "weekdays": [], "open": [] } });
        }
        let Some(db) = bridge.0.db.as_ref().ok() else {
            return json!({ "ok": false, "error": "本地数据服务不可用" });
        };
        let Some(data) = bridge
            .0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok())
        else {
            return json!({ "ok": false, "error": "游戏资料包数据不可用，无法汇总养成计划" });
        };
        let (roster_revision, growth_revision, inventory_revision) = bridge.role_data_revisions();
        let key = GrowthDashboardKey {
            uid: uid.clone(),
            roster_revision,
            growth_revision,
            inventory_revision,
            data_pointer: std::sync::Arc::as_ptr(&data) as usize,
            local_day: chrono::Local::now().date_naive().to_string(),
        };
        {
            let cache = bridge.0.cache.borrow();
            if let Some(entry) = cache.growth_dashboard.as_ref()
                && entry.key == key
            {
                return entry.value.clone();
            }
        }
        let value = crate::growth::bridge::dashboard(db, &data, &uid);
        bridge.0.cache.borrow_mut().growth_dashboard = Some(GrowthDashboardCache {
            key,
            value: value.clone(),
        });
        value
    }

    /// Deletes one saved growth plan for the active bridge database.
    pub(crate) fn growth_delete(kind: String, key: String, uid: String) -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        bridge.0.cache.borrow_mut().growth_dashboard = None;
        let Some(db) = bridge.0.db.as_ref().ok() else {
            return json!({ "ok": false, "error": "本地数据服务不可用" });
        };
        let Some(data) = bridge
            .0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok())
        else {
            return json!({ "ok": false, "error": "游戏资料包数据不可用，无法删除养成计划" });
        };
        crate::growth::bridge::delete(db, &data, &uid, &kind, &key)
    }

    /// Lists saved growth plans for one explicit UID and plan kind.
    pub(crate) fn growth_plans(kind: String, uid: String) -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        if uid.trim().is_empty() {
            return json!({ "ok": true, "uid": null, "items": [], "total": 0, "pageSize": 8 });
        }
        let Some(db) = bridge.0.db.as_ref().ok() else {
            return json!({ "ok": false, "error": "本机数据暂不可用" });
        };
        let Some(data) = bridge
            .0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok())
        else {
            return json!({ "ok": false, "error": "游戏资料包暂不可用，无法读取成长规划" });
        };
        crate::growth::bridge::saved_plans(db, &data, &uid, &kind)
    }

    /// Filters one growth catalog picker page by name or ID.
    pub(crate) fn growth_search(kind: String, query: String, page: u32) -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        let Some(data) = bridge
            .0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok())
        else {
            return json!({ "ok": false, "error": "游戏资料包暂不可用，无法读取养成规则" });
        };
        crate::growth::bridge::search(&data, &kind, &query, page as usize)
    }

    /// Returns metadata and initial input values for one growth editor item.
    pub(crate) fn growth_editor(kind: String, key: String, uid: String) -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        if uid.trim().is_empty() {
            return json!({ "ok": false, "error": "尚未选择游戏 UID" });
        }
        let Some(db) = bridge.0.db.as_ref().ok() else {
            return json!({ "ok": false, "error": "本机数据暂不可用" });
        };
        let Some(data) = bridge
            .0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok())
        else {
            return json!({ "ok": false, "error": "游戏资料包暂不可用，无法读取成长规划" });
        };
        crate::growth::bridge::editor(db, &data, &uid, &kind, &key)
    }

    /// Calculates requirements, stock gaps and material links for one draft.
    pub(crate) fn growth_preview(request: Value) -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        let uid = request
            .get("uid")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if uid.trim().is_empty() {
            return json!({ "ok": false, "error": "尚未选择游戏 UID" });
        }
        let Some(db) = bridge.0.db.as_ref().ok() else {
            return json!({ "ok": false, "error": "本机数据暂不可用" });
        };
        let Some(data) = bridge
            .0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok())
        else {
            return json!({ "ok": false, "error": "游戏资料包暂不可用，无法读取成长规划" });
        };
        crate::growth::bridge::preview(db, &data, uid, &request)
    }

    /// Validates and saves one growth plan draft.
    pub(crate) fn growth_save(request: Value) -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({ "ok": false, "notice": { "tone": "danger", "message": "unavailable" } });
        };
        bridge.0.cache.borrow_mut().growth_dashboard = None;
        let uid = request
            .get("uid")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if uid.trim().is_empty() {
            return json!({ "ok": false, "notice": { "tone": "danger", "message": "尚未选择游戏 UID" } });
        }
        let Some(db) = bridge.0.db.as_ref().ok() else {
            return json!({ "ok": false, "notice": { "tone": "danger", "message": "本机数据暂不可用" } });
        };
        let Some(data) = bridge
            .0
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok())
        else {
            return json!({ "ok": false, "notice": { "tone": "danger", "message": "游戏资料包暂不可用，无法读取成长规划" } });
        };
        crate::growth::bridge::save(db, &data, uid, &request)
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use crate::encyclopedia::bundled_bytes;
    use crate::inventory::archive::{Artifact, Inventory, Substat, Weapon};
    use crate::local_db::TempDb;
    use crate::roster::{self, Character, Talent};
    use std::{collections::BTreeMap, path::PathBuf};

    fn data() -> Result<Data, String> {
        Data::parse(&bundled_bytes()?)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one projection test covers cards, weapon, artifacts, stats and icons together"
    )]
    #[test]
    fn roster_detail_weapon_artifacts_stats_and_icons_project_from_pack() -> Result<(), String> {
        let temp = TempDb::with_uids("profile-bridge-projection", &["123456789"])?;
        let data = data()?;
        let uid = "123456789";
        let inventory = Inventory {
            weapons: vec![Weapon {
                key: "MistsplitterReforged".to_owned(),
                level: 90,
                ascension: 6,
                refinement: 2,
                location: Some("KamisatoAyaka".to_owned()),
                lock: Some(true),
                extra: BTreeMap::new(),
            }],
            artifacts: vec![
                Artifact {
                    set_key: "BlizzardStrayer".to_owned(),
                    slot_key: "flower".to_owned(),
                    rarity: 5,
                    main_stat_key: "hp".to_owned(),
                    level: 20,
                    substats: vec![Substat {
                        key: "critRate_".to_owned(),
                        value: 6.6,
                        initial_value: Some(3.3),
                        rolls: vec![3.3, 3.3],
                        extra: BTreeMap::new(),
                    }],
                    unactivated_substats: Vec::new(),
                    location: Some("KamisatoAyaka".to_owned()),
                    lock: Some(true),
                    extra: BTreeMap::new(),
                },
                Artifact {
                    set_key: "BlizzardStrayer".to_owned(),
                    slot_key: "plume".to_owned(),
                    rarity: 5,
                    main_stat_key: "atk".to_owned(),
                    level: 20,
                    substats: Vec::new(),
                    unactivated_substats: Vec::new(),
                    location: Some("KamisatoAyaka".to_owned()),
                    lock: Some(true),
                    extra: BTreeMap::new(),
                },
            ],
            materials: BTreeMap::new(),
        };
        crate::inventory::save_captured_inventory(&temp, uid, &inventory, 1_760_000_000_000)?;
        let characters = vec![Character {
            guid: Some("1001".to_owned()),
            config_id: Some("10000002".to_owned()),
            key: "KamisatoAyaka".to_owned(),
            element: Some("Cryo".to_owned()),
            level: 90,
            ascension: 6,
            constellation: 2,
            talent: Talent {
                auto: 9,
                skill: 10,
                burst: 10,
            },
        }];
        roster::save_captured(
            &temp,
            uid,
            &characters,
            1_760_000_000_000,
            1_760_000_000_100,
        )?;

        let equipment = crate::inventory::equipment_projection(&temp, uid)?;
        let card = roster_card_json(&characters[0], Some(&data), &equipment);
        assert_eq!(card["weapon"]["key"], "MistsplitterReforged");
        assert_eq!(card["weapon"]["icon"]["kind"], "weapon");
        assert_eq!(card["artifactSet"]["setKey"], "BlizzardStrayer");
        assert_eq!(card["growthKey"], "10000002");
        assert_eq!(card["talentLine"], "天赋：9、10、10");
        assert_eq!(card["gachaIcon"]["kind"], "gacha");

        let view = DetailView {
            db: &temp,
            uid,
            character: &characters[0],
            roster: &characters,
            source_ms: 1_760_000_000_000,
            data: Some(&data),
            equipment: &equipment,
        };
        let weapon = weapon_json(&view);
        assert_eq!(weapon["equipped"], true);
        assert_eq!(weapon["icon"]["kind"], "weapon");
        assert!(weapon["baseAttack"].is_string());
        let artifacts = artifacts_json(&view, None);
        assert_eq!(artifacts["count"], 2);
        assert_eq!(artifacts["slots"][0]["hasArtifact"], true);
        assert_eq!(artifacts["slots"][0]["mainStatValue"], "4780");
        assert_eq!(artifacts["slots"][0]["substats"][0]["label"], "暴击率");
        assert_eq!(artifacts["slots"][0]["substats"][0]["rolls"], 2);
        assert_eq!(artifacts["setEffects"][0]["setKey"], "BlizzardStrayer");
        let stats = static_stats_json(&view, &artifacts);
        assert_eq!(stats["rows"].as_array().map(Vec::len), Some(6));
        assert_eq!(stats["summary"], "基础 + 武器 + 圣遗物词条汇总");
        assert_eq!(stats["rows"][4]["label"], "暴击率 / 暴击伤害");
        assert_eq!(
            stats["rows"][4]["testId"],
            "profile-character-detail-stat-crit-pair"
        );

        let entry = data
            .by_good_key("KamisatoAyaka")
            .ok_or("missing Ayaka entry")?;
        let character = data.character(entry).ok_or("missing Ayaka")?;
        let depot = data_skill_depot(character, Some("Cryo")).ok_or("missing depot")?;
        assert_eq!(depot.normal_attack.icon_name, "Skill_A_01");
        assert_ne!(depot.constellations[0].icon_name, "");
        assert_ne!(depot.passives[0].icon_name, "");
        let gacha = crate::item_icon::gacha_icon_url(&data, entry, Some("10000002"))
            .ok_or("missing gacha url")?;
        let avatar = crate::item_icon::character_icon_url(&data, entry, Some("10000002"))
            .ok_or("missing avatar url")?;
        assert_ne!(gacha, avatar);
        assert!(
            crate::item_icon::trusted_https_url(&gacha).is_some(),
            "{gacha}"
        );
        assert!(!gacha.contains("/character_icon/"));
        assert!(!gacha.contains("UI_AvatarIcon_"));
        assert!(!gacha.contains("UI_Gacha_AvatarImg_"));
        let skill = crate::item_icon::ability_icon_url_by_kind(
            &data,
            entry,
            crate::item_icon::AbilityKind::Skill(crate::item_icon::AbilitySlot::ElementalSkill),
            &depot.elemental_skill.icon_name,
            Some("10000002"),
            Some("Cryo"),
        )
        .ok_or("missing skill icon url")?;
        assert!(crate::item_icon::trusted_https_url(&skill).is_some());
        assert!(!skill.contains("/equip/"));
        let passive = crate::item_icon::ability_icon_url_by_kind(
            &data,
            entry,
            crate::item_icon::AbilityKind::Passive(0),
            &depot.passives[0].icon_name,
            Some("10000002"),
            Some("Cryo"),
        )
        .ok_or("missing passive icon url")?;
        assert!(crate::item_icon::trusted_https_url(&passive).is_some());
        let constellation = crate::item_icon::ability_icon_url_by_kind(
            &data,
            entry,
            crate::item_icon::AbilityKind::Constellation(1),
            &depot.constellations[0].icon_name,
            Some("10000002"),
            Some("Cryo"),
        )
        .ok_or("missing constellation icon url")?;
        assert!(crate::item_icon::trusted_https_url(&constellation).is_some());
        assert!(!constellation.contains("/equip/"));
        assert_ability_icon_refs_cover_skills_passives_and_constellations(&characters[0]);
        Ok(())
    }

    fn assert_ability_icon_refs_cover_skills_passives_and_constellations(character: &Character) {
        let skill = ability_icon_ref("skill", character, "elementalSkill", None, 5);
        assert_eq!(skill["kind"], "skill");
        assert_eq!(skill["slot"], "elementalSkill");
        let passive = ability_icon_ref("passive", character, "", Some(0), 5);
        assert_eq!(passive["kind"], "passive");
        assert_eq!(passive["index"], "0");
        let constellation = ability_icon_ref("constellation", character, "", Some(1), 5);
        assert_eq!(constellation["kind"], "constellation");
        assert_eq!(constellation["index"], "1");
        assert!(constellation.get("level").is_none());
        let gacha = json!({
            "kind": "gacha",
            "key": character.key,
            "configId": character.config_id,
            "rarity": 5,
        });
        assert_eq!(gacha["kind"], "gacha");
    }

    #[test]
    fn icon_bridge_reports_ready_missing_and_classified_failure_statuses() {
        let ready =
            profile_icon_outcome_json(ImageOutcome::Cached(PathBuf::from("C:\\cache\\a.png")));
        assert_eq!(ready["status"], "ready");
        assert!(ready["path"].as_str().is_some());
        assert!(ready["reason"].is_null());

        let missing = profile_icon_missing_json("unresolved");
        assert_eq!(missing["status"], "missing");
        assert!(missing["path"].is_null());
        assert_eq!(missing["reason"], "unresolved");

        let failed = profile_icon_outcome_json(ImageOutcome::Placeholder {
            svg: String::new(),
            failure: crate::image_cache::ImageFailure::HttpStatus(404),
        });
        assert_eq!(failed["status"], "failed");
        assert!(failed["path"].is_null());
        assert_eq!(failed["reason"], "not_found");

        let offline = profile_icon_outcome_json(ImageOutcome::Placeholder {
            svg: String::new(),
            failure: crate::image_cache::ImageFailure::Offline,
        });
        assert_eq!(offline["reason"], "offline");
    }

    #[test]
    fn icon_resolver_keeps_override_and_index_only_constellation_semantics() -> Result<(), String> {
        let data = data()?;
        let character_request = json!({
            "kind": "character",
            "key": "KamisatoAyaka",
            "configId": "10000002",
        });
        let (character_url, _) =
            resolve_profile_icon_asset(&data, &character_request).ok_or("missing character url")?;
        assert!(character_url.ends_with("/character_icon/UI_AvatarIcon_Ayaka.png"));

        let gacha_request = json!({
            "kind": "gacha",
            "key": "KamisatoAyaka",
            "configId": "10000002",
        });
        let (gacha_url, _) =
            resolve_profile_icon_asset(&data, &gacha_request).ok_or("missing gacha url")?;
        assert_ne!(gacha_url, character_url);
        assert!(!gacha_url.contains("/character_icon/"));
        assert!(!gacha_url.contains("UI_AvatarIcon_"));
        assert!(!gacha_url.contains("UI_Gacha_AvatarImg_"));
        let traveler_gacha_request = json!({
            "kind": "gacha",
            "key": "Traveler",
            "configId": "10000005",
        });
        assert!(
            resolve_profile_icon_asset(&data, &traveler_gacha_request).is_none(),
            "Traveler has no verified splash and must resolve to a missing state"
        );

        let skill_request = json!({
            "kind": "skill",
            "key": "KamisatoAyaka",
            "slot": "elementalSkill",
            "element": "Cryo",
            "configId": "10000002",
            "rarity": 5,
        });
        let (skill_url, _) =
            resolve_profile_icon_asset(&data, &skill_request).ok_or("missing skill url")?;
        assert!(crate::item_icon::trusted_https_url(&skill_url).is_some());
        assert!(!skill_url.contains("/equip/"));

        let constellation_request = json!({
            "kind": "constellation",
            "key": "KamisatoAyaka",
            "element": "Cryo",
            "configId": "10000002",
            "index": "1",
            "rarity": 5,
        });
        let (constellation_url, _) = resolve_profile_icon_asset(&data, &constellation_request)
            .ok_or("missing index-only constellation url")?;
        assert!(crate::item_icon::trusted_https_url(&constellation_url).is_some());
        assert!(!constellation_url.contains("/equip/"));
        Ok(())
    }
}

#[cfg(all(test, target_os = "windows"))]
#[path = "profile_bridge_tests.rs"]
mod cached_tests;
