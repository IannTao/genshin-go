//! Full-shell harness built on top of the registry-free [`PageHarness`].

use super::super::page_harness::{
    PageHarness, SAMPLE_DAY, TempDirGuard, TestDesktopHost, TestMiyoushe,
};
use super::super::{DesktopHost, MiyoushePort, WorkbenchRuntime, launcher};
use crate::{
    game_proxy::{
        DisabledReason, EquippedSlot, GameProxyPort, GameProxyStatus, ProxyConnection,
        ProxyMismatch, WearCommand, WearReport, WearSlotReport, WearSlotStatus,
        protocol::{AgentEvent, Artifact, ArtifactSlot},
    },
    local_db::{AppDataDir, LocalDb},
};
use nsh_core::prelude::*;
use std::{
    cell::RefCell,
    collections::HashMap,
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) struct LayoutHarness {
    ui: PageHarness,
    pub(crate) root: Rc<TempDirGuard>,
    discovered: Vec<PathBuf>,
    saved: Option<PathBuf>,
    running: bool,
    proxy: String,
    proxy_control: Arc<LayoutProxyControl>,
    persist_settings: bool,
}
#[derive(Default)]
pub(crate) struct LayoutProxyControl {
    staged_events: Mutex<Vec<AgentEvent>>,
    wear_log: Mutex<Vec<WearCommand>>,
    disconnected: AtomicBool,
}

impl LayoutProxyControl {
    fn stage_events(&self, events: &[AgentEvent]) {
        self.staged_events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(events.iter().cloned());
    }

    fn take_staged_events(&self) -> Vec<AgentEvent> {
        self.staged_events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
            .collect()
    }

    fn record_wear(&self, command: WearCommand) {
        self.wear_log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(command);
    }

    pub(crate) fn wear_commands(&self) -> Vec<WearCommand> {
        self.wear_log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn mark_disconnected(&self) {
        self.disconnected.store(true, Ordering::SeqCst);
    }

    pub(crate) fn is_disconnected(&self) -> bool {
        self.disconnected.load(Ordering::SeqCst)
    }
}

struct LayoutGameProxy {
    status: Signal<GameProxyStatus>,
    active_uid: Signal<Option<String>>,
    scene_id: Signal<Option<u32>>,
    team: Signal<Vec<u64>>,
    pending_events: RefCell<Vec<AgentEvent>>,
    event_revision: Signal<u64>,
    control: Arc<LayoutProxyControl>,
    equipment: RefCell<HashMap<u64, Vec<EquippedSlot>>>,
}

impl LayoutGameProxy {
    fn new(
        status: Signal<GameProxyStatus>,
        active_uid: Signal<Option<String>>,
        scene_id: Signal<Option<u32>>,
        team: Signal<Vec<u64>>,
        event_revision: Signal<u64>,
        control: Arc<LayoutProxyControl>,
    ) -> Self {
        Self {
            status,
            active_uid,
            scene_id,
            team,
            pending_events: RefCell::new(Vec::new()),
            event_revision,
            control,
            equipment: RefCell::new(HashMap::new()),
        }
    }

    fn flush_staged(&self) {
        let events = self.control.take_staged_events();
        if events.is_empty() {
            return;
        }
        for event in &events {
            match event {
                AgentEvent::UidReadable { uid } => self.active_uid.set(Some(uid.to_string())),
                AgentEvent::SceneChanged { scene_id } => self.scene_id.set(Some(*scene_id)),
                AgentEvent::TeamChanged { members } => self.team.set(members.clone()),
            }
        }
        self.pending_events.borrow_mut().extend(events);
        self.event_revision
            .update(|revision| *revision = revision.wrapping_add(1));
    }
}

impl GameProxyPort for LayoutGameProxy {
    fn status(&self) -> GameProxyStatus {
        self.status.get()
    }

    fn active_uid(&self) -> Option<String> {
        self.active_uid.get()
    }

    fn artifacts(&self) -> Result<Vec<Artifact>, String> {
        if !self.status.get().writable() {
            return Err("测试代理未连接".into());
        }
        Ok(layout_agent_artifacts())
    }

    fn wear(&self, command: WearCommand) -> Result<WearReport, String> {
        if !self.status.get().writable() {
            return Err("测试代理未连接".into());
        }
        self.control.record_wear(command.clone());
        let slots = command
            .slots
            .iter()
            .map(|slot| WearSlotReport {
                slot: slot.slot,
                status: if slot.artifact_guid == 7004 {
                    WearSlotStatus::Failed
                } else {
                    WearSlotStatus::Equipped
                },
                detail: if slot.artifact_guid == 7004 {
                    "游戏拒绝写入该实例".into()
                } else {
                    String::new()
                },
            })
            .collect();
        let mut equipment = self.equipment.borrow_mut();
        let target = equipment
            .entry(command.character_guid)
            .or_insert_with(|| layout_agent_equipment(command.character_guid));
        for slot in &command.slots {
            if let Some(existing) = target.iter_mut().find(|item| item.slot == slot.slot) {
                existing.artifact_guid = slot.artifact_guid;
            } else {
                target.push(EquippedSlot {
                    slot: slot.slot,
                    artifact_guid: slot.artifact_guid,
                });
            }
        }
        Ok(WearReport { slots })
    }

    fn equipment(&self, character_guid: u64) -> Result<Vec<EquippedSlot>, String> {
        if !self.status.get().writable() {
            return Err("测试代理未连接".into());
        }
        Ok(self
            .equipment
            .borrow()
            .get(&character_guid)
            .cloned()
            .unwrap_or_else(|| layout_agent_equipment(character_guid)))
    }

    fn scene_id(&self) -> Option<u32> {
        self.scene_id.get()
    }

    fn team(&self) -> Vec<u64> {
        self.team.get()
    }

    fn drain_events(&self) -> Vec<AgentEvent> {
        self.pending_events.borrow_mut().drain(..).collect()
    }

    fn event_revision(&self) -> u64 {
        self.event_revision.get()
    }

    fn disconnect(&self) {
        self.control.mark_disconnected();
    }
}

fn layout_agent_artifacts() -> Vec<Artifact> {
    [
        (7001, ArtifactSlot::Flower, "fp-7001", Some(1002)),
        (7005, ArtifactSlot::Plume, "fp-7005", None),
        (7003, ArtifactSlot::Goblet, "fp-7003-changed", None),
        (7004, ArtifactSlot::Circlet, "fp-7004", None),
    ]
    .into_iter()
    .map(|(guid, slot, fingerprint, equipped_by)| Artifact {
        guid,
        config_id: 2000 + u32::try_from(guid % 1000).unwrap_or_default(),
        set_id: 150,
        slot,
        level: 20,
        rarity: 5,
        main_stat: "hp".into(),
        sub_stats: Vec::new(),
        equipped_by,
        locked: false,
        fingerprint: fingerprint.into(),
    })
    .collect()
}

fn layout_agent_equipment(character_guid: u64) -> Vec<EquippedSlot> {
    if character_guid == 1002 {
        vec![EquippedSlot {
            slot: ArtifactSlot::Flower,
            artifact_guid: 7001,
        }]
    } else {
        Vec::new()
    }
}

fn proxy_connected() -> GameProxyStatus {
    GameProxyStatus::Connected(ProxyConnection {
        agent_version: "1.0.0".into(),
        game_build: "5.0.0".into(),
        protocol_version: crate::game_proxy::AGENT_PROTOCOL_VERSION.into(),
    })
}

fn proxy_mismatch() -> GameProxyStatus {
    GameProxyStatus::VersionMismatch(ProxyMismatch {
        agent_version: "1.0.0".into(),
        game_build: "5.0.0".into(),
        protocol_version: "2".into(),
        expected_protocol: crate::game_proxy::AGENT_PROTOCOL_VERSION.into(),
    })
}

fn proxy_status_from_key(key: &str) -> GameProxyStatus {
    match key {
        "injection-disabled" => GameProxyStatus::InjectionDisabled(DisabledReason::MasterOff),
        "game-not-running" => GameProxyStatus::GameNotRunning,
        "connected" => proxy_connected(),
        "version-mismatch" => proxy_mismatch(),
        _ => GameProxyStatus::Disconnected,
    }
}

fn proxy_config(value: &str) -> (GameProxyStatus, Option<String>) {
    match value.split_once(':') {
        Some((key, uid)) => (proxy_status_from_key(key), Some(uid.to_owned())),
        None => (proxy_status_from_key(value), None),
    }
}

fn proxy_test_controls(status: Signal<GameProxyStatus>, proxy: Rc<LayoutGameProxy>) -> View {
    view()
        .test_id("proxy-test-controls")
        .w(px(0.0))
        .h(px(0.0))
        .flex_row()
        .children(
            [
                "injection-disabled",
                "game-not-running",
                "disconnected",
                "connected",
                "version-mismatch",
            ]
            .into_iter()
            .map(|key| {
                let value = proxy_status_from_key(key);
                view()
                    .test_id(&format!("proxy-set-{key}"))
                    .w(px(0.0))
                    .h(px(0.0))
                    .on_press(move || status.set(value.clone()))
                    .into_element()
            }),
        )
        .child(
            view()
                .test_id("proxy-flush-events")
                .w(px(0.0))
                .h(px(0.0))
                .on_press(move || proxy.flush_staged()),
        )
}

impl Deref for LayoutHarness {
    type Target = PageHarness;

    fn deref(&self) -> &Self::Target {
        &self.ui
    }
}

impl DerefMut for LayoutHarness {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.ui
    }
}

impl LayoutHarness {
    pub(crate) fn open(
        width: f32,
        height: f32,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        uids: &[String],
    ) -> Result<Self, String> {
        Self::open_prepared(width, height, discovered, saved, |db| {
            for uid in uids {
                db.select_uid(uid, true)?;
            }
            Ok(())
        })
    }

    pub(crate) fn open_prepared(
        width: f32,
        height: f32,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    ) -> Result<Self, String> {
        Self::open_prepared_at(width, height, discovered, saved, false, prepare)
    }

    fn open_prepared_at(
        width: f32,
        height: f32,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        persist_settings: bool,
        prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    ) -> Result<Self, String> {
        Self::open_prepared_running(
            width,
            height,
            discovered,
            saved,
            false,
            persist_settings,
            prepare,
        )
    }

    fn open_prepared_running(
        width: f32,
        height: f32,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        running: bool,
        persist_settings: bool,
        prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    ) -> Result<Self, String> {
        let root = Rc::new(TempDirGuard::new("layout")?);
        Self::open_at(
            width,
            height,
            root,
            discovered,
            saved,
            running,
            persist_settings,
            "disconnected".to_owned(),
            Some(prepare),
        )
    }

    pub(crate) fn open_prepared_proxy(
        width: f32,
        height: f32,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        proxy: &str,
        prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    ) -> Result<Self, String> {
        let root = Rc::new(TempDirGuard::new("layout")?);
        Self::open_at(
            width,
            height,
            root,
            discovered,
            saved,
            false,
            false,
            proxy.to_owned(),
            Some(prepare),
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one harness setup carries the window, shared root, fixture paths, proxy, and prepare hook"
    )]
    fn open_at(
        width: f32,
        height: f32,
        root: Rc<TempDirGuard>,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        running: bool,
        persist_settings: bool,
        proxy: String,
        prepare: Option<impl FnOnce(&LocalDb) -> Result<(), String>>,
    ) -> Result<Self, String> {
        let app_data = AppDataDir::new(&root.0)?;
        {
            let db = LocalDb::open(app_data)?;
            if let Some(prepare) = prepare {
                prepare(&db)?;
            }
        }
        let desktop = Rc::new(TestDesktopHost::new(discovered.clone(), running));
        let proxy_control = Arc::new(LayoutProxyControl::default());
        let root_path = root.0.clone();
        let saved_for_view = saved.clone();
        let proxy_for_view = proxy.clone();
        let desktop_for_view = Rc::clone(&desktop);
        let proxy_control_for_view = Arc::clone(&proxy_control);
        let ui = PageHarness::open(width, height, move || {
            let (initial_status, initial_uid) = proxy_config(&proxy_for_view);
            let status = signal(initial_status);
            let active_uid = signal(initial_uid);
            let scene_id = signal(None::<u32>);
            let team = signal(Vec::<u64>::new());
            let event_revision = signal(0_u64);
            let proxy = Rc::new(LayoutGameProxy::new(
                status,
                active_uid,
                scene_id,
                team,
                event_revision,
                proxy_control_for_view,
            ));
            let game_proxy: Rc<dyn GameProxyPort> = proxy.clone();
            let miyoushe: Rc<dyn MiyoushePort> = Rc::new(TestMiyoushe::new(SAMPLE_DAY));
            let mut runtime = match AppDataDir::new(&root_path) {
                Ok(directory) => WorkbenchRuntime::headless(Ok(directory)),
                Err(error) => WorkbenchRuntime::headless(Err(error)),
            };
            if !persist_settings {
                runtime = runtime.with_in_memory_settings();
            }
            if let Some(saved) = saved_for_view
                && runtime
                    .settings
                    .default_directory()
                    .ok()
                    .flatten()
                    .is_none()
            {
                let _ = runtime
                    .settings
                    .set_default_directory(Some(Path::new(&saved)));
            }
            let desktop: Rc<dyn DesktopHost> = desktop_for_view;
            let runtime = runtime
                .with_desktop(desktop)
                .with_miyoushe(miyoushe)
                .with_game_proxy(game_proxy);
            view()
                .w_full()
                .h_full()
                .child(launcher(runtime))
                .child(proxy_test_controls(status, proxy))
        });
        Ok(Self {
            ui,
            root,
            discovered,
            saved,
            running,
            proxy,
            proxy_control,
            persist_settings,
        })
    }

    pub(crate) fn reopen(&self, width: f32, height: f32) -> Result<Self, String> {
        Self::open_at(
            width,
            height,
            self.root.clone(),
            self.discovered.clone(),
            self.saved.clone(),
            self.running,
            self.persist_settings,
            self.proxy.clone(),
            None::<fn(&LocalDb) -> Result<(), String>>,
        )
    }

    pub(crate) fn set_proxy_status(&mut self, key: &str) {
        self.press(&format!("proxy-set-{key}"));
    }

    pub(crate) fn push_proxy_events(&mut self, events: &[AgentEvent]) {
        self.proxy_control.stage_events(events);
        self.press("proxy-flush-events");
    }

    pub(crate) fn wear_commands(&self) -> Vec<WearCommand> {
        self.proxy_control.wear_commands()
    }

    pub(crate) fn proxy_control(&self) -> Arc<LayoutProxyControl> {
        Arc::clone(&self.proxy_control)
    }
}
