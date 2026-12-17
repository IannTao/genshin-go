use super::{
    DesktopHost, LoginItemRead, LoginItemState, LoginItemWrite, MiyoushePort, PlaytimeSample,
    WorkbenchRuntime, launcher,
};
use crate::{
    accounts::Authorization,
    community_sign_in::{
        Operation as CommunityOperation, Reward, SignInRequest as CommunitySignInRequest,
        SignInResult,
    },
    game_proxy::{
        DisabledReason, EquippedSlot, GameProxyPort, GameProxyStatus, ProxyConnection,
        ProxyMismatch, WearCommand, WearReport, WearSlotReport, WearSlotStatus,
        protocol::{AgentEvent, Artifact, ArtifactSlot},
    },
    game_sign_in::{
        GameSignInRecord, GameSignInResult, GameSignInStatus, Operation as GameOperation,
    },
    local_db::{AppDataDir, LocalDb},
    profile::VerifiedAccount,
    sign_in::{Clock, Completion},
};
use genshin_go_ui::spacing::{SIDEBAR_COLLAPSED_WIDTH, SIDEBAR_EXPANDED_WIDTH};
use genshin_go_ui::tokens::{
    ACCENT, BODY_INK, BORDER, CARD, CONTROL, INK, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK, PAPER,
    PRIMARY_BG, PRIMARY_INK, SURFACE, TABLE_HEADER,
};
use nsh_core::{
    ApproxTextEngine, Bounds, Color, Core, EventKind, EventPayload, MountBatch, MountItem, NodeId,
    Points, ViewKind, element::Root, prelude::*,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, UNIX_EPOCH},
};

const SAMPLE_WALL: u64 = 1_800_000_000;
const SAMPLE_DAY: u64 = SAMPLE_WALL / 86_400;

#[derive(Clone, Copy)]
struct LayoutMiyoushe {
    day: u64,
}

impl MiyoushePort for LayoutMiyoushe {
    fn sign_in_clock(&self) -> Option<Clock> {
        Some(Clock {
            day: self.day,
            suspended: Duration::ZERO,
        })
    }

    fn community_sign_in(&self, _request: CommunitySignInRequest) -> CommunityOperation {
        Box::pin(async {
            Ok(SignInResult {
                completion: Completion::AlreadySigned,
                reward_claimed: true,
                reward: Some(Reward {
                    name: "米游币".into(),
                    count: 30,
                }),
            })
        })
    }

    fn game_sign_in(&self, _request: crate::game_sign_in::GameSignInRequest) -> GameOperation {
        Box::pin(async {
            Ok(GameSignInResult {
                completion: Completion::AlreadySigned,
                reward_name: Some("原石".into()),
                reward_count: Some(20),
                month_signed_days: Some(12),
            })
        })
    }

    fn sync_mihoyo_materials(
        &self,
        _request: crate::launcher::MaterialSyncRequest,
    ) -> crate::launcher::MaterialSyncOperation {
        Box::pin(async {
            Ok(std::collections::BTreeMap::from([
                ("Mora".to_owned(), 500),
                ("Wolfhook".to_owned(), 42),
            ]))
        })
    }
}

struct LayoutLoginItem {
    state: Mutex<LoginItemState>,
    calls: Mutex<Vec<bool>>,
}

impl LayoutLoginItem {
    fn new(state: LoginItemState) -> Self {
        Self {
            state: Mutex::new(state),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn state(&self) -> LoginItemState {
        *self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn calls(&self) -> Vec<bool> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

static NEXT_LOGIN_ITEM_ID: AtomicU64 = AtomicU64::new(1);
static LOGIN_ITEMS: LazyLock<Mutex<HashMap<u64, Arc<LayoutLoginItem>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn register_login_item(state: LoginItemState) -> (u64, Arc<LayoutLoginItem>) {
    let id = NEXT_LOGIN_ITEM_ID.fetch_add(1, Ordering::Relaxed);
    let control = Arc::new(LayoutLoginItem::new(state));
    LOGIN_ITEMS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(id, Arc::clone(&control));
    (id, control)
}

fn take_login_item(id: u64) -> Arc<LayoutLoginItem> {
    LOGIN_ITEMS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&id)
        .unwrap_or_else(|| Arc::new(LayoutLoginItem::new(LoginItemState::Unavailable)))
}

thread_local! {
    static NEXT_LOGIN_ITEM_STATE: std::cell::RefCell<Option<LoginItemState>> =
        const { std::cell::RefCell::new(None) };
}

fn seed_login_item(state: LoginItemState) {
    NEXT_LOGIN_ITEM_STATE.with(|seed| *seed.borrow_mut() = Some(state));
}

fn take_seeded_login_item() -> LoginItemState {
    NEXT_LOGIN_ITEM_STATE.with(|seed| seed.borrow_mut().take().unwrap_or(LoginItemState::Disabled))
}

struct LayoutDesktop {
    discovered: Vec<PathBuf>,
    running: bool,
    login_item: Arc<LayoutLoginItem>,
}

impl DesktopHost for LayoutDesktop {
    fn discover(&self) -> Result<Vec<PathBuf>, String> {
        Ok(self.discovered.clone())
    }

    fn validate(&self, directory: &Path) -> Result<PathBuf, String> {
        Ok(directory.to_path_buf())
    }

    fn playtime_sample(&self) -> Result<PlaytimeSample, String> {
        Ok(PlaytimeSample {
            running: self.running,
            wall_clock: UNIX_EPOCH + Duration::from_secs(SAMPLE_WALL),
            active: Duration::from_secs(SAMPLE_WALL),
        })
    }

    fn login_item(&self) -> LoginItemRead {
        let state = self.login_item.state();
        Box::pin(async move { state })
    }

    fn set_login_item(&self, enabled: bool) -> LoginItemWrite {
        self.login_item
            .calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(enabled);
        let state = self.login_item.state();
        if state == LoginItemState::Unavailable {
            return Box::pin(async { Err("当前环境不支持开机自启".to_owned()) });
        }
        let next = if enabled {
            LoginItemState::Enabled
        } else {
            LoginItemState::Disabled
        };
        *self
            .login_item
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = next;
        Box::pin(async move { Ok(next) })
    }
}

#[derive(Default)]
struct LayoutProxyControl {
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

    fn wear_commands(&self) -> Vec<WearCommand> {
        self.wear_log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn mark_disconnected(&self) {
        self.disconnected.store(true, Ordering::SeqCst);
    }

    fn is_disconnected(&self) -> bool {
        self.disconnected.load(Ordering::SeqCst)
    }
}

static NEXT_PROXY_CONTROL_ID: AtomicU64 = AtomicU64::new(1);
static PROXY_CONTROLS: LazyLock<Mutex<HashMap<u64, Arc<LayoutProxyControl>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn register_proxy_control() -> (u64, Arc<LayoutProxyControl>) {
    let id = NEXT_PROXY_CONTROL_ID.fetch_add(1, Ordering::Relaxed);
    let control = Arc::new(LayoutProxyControl::default());
    PROXY_CONTROLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(id, Arc::clone(&control));
    (id, control)
}

fn take_proxy_control(id: u64) -> Arc<LayoutProxyControl> {
    PROXY_CONTROLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&id)
        .unwrap_or_else(|| Arc::new(LayoutProxyControl::default()))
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

#[derive(Clone, PartialEq, Props)]
struct TestLauncherProps {
    data_dir: Prop<String>,
    discovered: Prop<Vec<String>>,
    saved: Prop<Option<String>>,
    running: Prop<bool>,
    proxy: Prop<String>,
    proxy_control_id: Prop<u64>,
    login_item_id: Prop<u64>,
    in_memory_settings: Prop<bool>,
}

#[component]
fn TestLauncher(props: TestLauncherProps) -> impl IntoElement {
    let desktop: Rc<dyn DesktopHost> = Rc::new(LayoutDesktop {
        discovered: props
            .discovered
            .get_untracked()
            .into_iter()
            .map(PathBuf::from)
            .collect(),
        running: props.running.get_untracked(),
        login_item: take_login_item(props.login_item_id.get_untracked()),
    });
    let miyoushe: Rc<dyn MiyoushePort> = Rc::new(LayoutMiyoushe { day: SAMPLE_DAY });
    let (initial_status, initial_uid) = proxy_config(&props.proxy.get_untracked());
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
        take_proxy_control(props.proxy_control_id.get_untracked()),
    ));
    let game_proxy: Rc<dyn GameProxyPort> = proxy.clone();
    let mut runtime = match AppDataDir::new(props.data_dir.get_untracked()) {
        Ok(directory) => WorkbenchRuntime::headless(Ok(directory)),
        Err(error) => WorkbenchRuntime::headless(Err(error)),
    };
    if props.in_memory_settings.get_untracked() {
        runtime = runtime.with_in_memory_settings();
    }
    if let Some(saved) = props.saved.get_untracked()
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
    let runtime = runtime
        .with_desktop(desktop)
        .with_miyoushe(miyoushe)
        .with_game_proxy(game_proxy);
    view()
        .w_full()
        .h_full()
        .child(launcher(runtime))
        .child(proxy_test_controls(status, proxy))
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

const SHARED_TEST_IDS: &[&str] = &["launcher-page-title", "launcher-page-shell"];

const SIDEBAR_NAV_IDS: [&str; 9] = [
    "nav-home",
    "nav-game",
    "nav-community",
    "nav-profile",
    "nav-wishes",
    "nav-inventory",
    "nav-achievements",
    "nav-encyclopedia",
    "nav-plugins",
];

const SETTINGS_TAB_IDS: [(&str, &str); 4] = [
    ("settings-tab-general", "settings-tab-indicator-general"),
    ("settings-tab-update", "settings-tab-indicator-update"),
    ("settings-tab-library", "settings-tab-indicator-library"),
    ("settings-tab-about", "settings-tab-indicator-about"),
];

/// Seed state a page contract is evaluated against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageDataState {
    /// No UID, no authorization, no imported records.
    Empty,
    /// One active UID with authorization, roster, inventory, wishes, and achievements.
    Filled,
}

struct LayoutHarness {
    core: Core<ApproxTextEngine>,
    node_test_ids: HashMap<NodeId, String>,
    ids: HashMap<String, NodeId>,
    frames: HashMap<NodeId, Bounds<Points>>,
    parents: HashMap<NodeId, NodeId>,
    attached: HashSet<NodeId>,
    hidden: HashSet<NodeId>,
    horizontal_scrolls: HashSet<NodeId>,
    texts: HashMap<NodeId, String>,
    labels: HashMap<NodeId, String>,
    backgrounds: HashMap<NodeId, u32>,
    kinds: HashMap<NodeId, ViewKind>,
    roles: HashMap<NodeId, AccessibilityRole>,
    disabled_nodes: HashSet<NodeId>,
    opacities: HashMap<NodeId, f32>,
    text_spans: HashMap<NodeId, Vec<(Color, f32, u16)>>,
    root: Rc<TempDirGuard>,
    discovered: Vec<PathBuf>,
    saved: Option<PathBuf>,
    running: bool,
    proxy: String,
    proxy_control: Arc<LayoutProxyControl>,
    login_item: Arc<LayoutLoginItem>,
    persist_settings: bool,
}

impl LayoutHarness {
    fn open(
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

    /// Opens the harness with a persisted `settings.json`, for tests that
    /// verify appearance preferences across a reopen.
    fn open_persisting(
        width: f32,
        height: f32,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        uids: &[String],
    ) -> Result<Self, String> {
        Self::open_prepared_at(width, height, discovered, saved, true, |db| {
            for uid in uids {
                db.select_uid(uid, true)?;
            }
            Ok(())
        })
    }

    fn open_prepared(
        width: f32,
        height: f32,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    ) -> Result<Self, String> {
        Self::open_prepared_at(width, height, discovered, saved, false, prepare)
    }

    /// Like [`Self::open_prepared`], with settings written to `settings.json`.
    fn open_prepared_persisting(
        width: f32,
        height: f32,
        discovered: Vec<PathBuf>,
        saved: Option<PathBuf>,
        prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    ) -> Result<Self, String> {
        Self::open_prepared_at(width, height, discovered, saved, true, prepare)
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

    fn open_prepared_proxy(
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
        let data_dir = root.0.to_string_lossy().into_owned();
        let discovered_props: Vec<String> = discovered
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let saved_props = saved
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned());
        let mut core = Core::new(ApproxTextEngine, size(px(width), px(height)));
        core.set_content_culling(false);
        let proxy_props = proxy.clone();
        let (proxy_control_id, proxy_control) = register_proxy_control();
        let (login_item_id, login_item) = register_login_item(take_seeded_login_item());
        core.mount_root(&Root::new::<TestLauncher>(move || TestLauncherProps {
            data_dir: Prop::new(data_dir.clone()),
            discovered: Prop::new(discovered_props.clone()),
            saved: Prop::new(saved_props.clone()),
            running: Prop::new(running),
            proxy: Prop::new(proxy_props.clone()),
            proxy_control_id: Prop::new(proxy_control_id),
            login_item_id: Prop::new(login_item_id),
            in_memory_settings: Prop::new(!persist_settings),
        }));
        let mut harness = Self {
            core,
            node_test_ids: HashMap::new(),
            ids: HashMap::new(),
            frames: HashMap::new(),
            parents: HashMap::new(),
            attached: HashSet::new(),
            hidden: HashSet::new(),
            horizontal_scrolls: HashSet::new(),
            texts: HashMap::new(),
            labels: HashMap::new(),
            backgrounds: HashMap::new(),
            kinds: HashMap::new(),
            roles: HashMap::new(),
            disabled_nodes: HashSet::new(),
            opacities: HashMap::new(),
            text_spans: HashMap::new(),
            root,
            discovered,
            saved,
            running,
            proxy,
            proxy_control,
            login_item,
            persist_settings,
        };
        harness.sync();
        Ok(harness)
    }

    fn reopen(&self, width: f32, height: f32) -> Result<Self, String> {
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

    fn set_proxy_status(&mut self, key: &str) {
        self.press(&format!("proxy-set-{key}"));
    }

    fn push_proxy_events(&mut self, events: &[AgentEvent]) {
        self.proxy_control.stage_events(events);
        self.press("proxy-flush-events");
    }

    fn wear_commands(&self) -> Vec<WearCommand> {
        self.proxy_control.wear_commands()
    }

    fn proxy_control(&self) -> Arc<LayoutProxyControl> {
        Arc::clone(&self.proxy_control)
    }

    fn login_item_calls(&self) -> Vec<bool> {
        self.login_item.calls()
    }

    fn login_item_state(&self) -> LoginItemState {
        self.login_item.state()
    }

    fn set_system_login_item(&self, state: LoginItemState) {
        *self
            .login_item
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = state;
    }

    fn run_tasks(&mut self) {
        for _ in 0..8 {
            self.core.run_component_tasks();
            self.sync();
        }
    }

    fn quit(&mut self) {
        let _ = self.core.start_quit();
        self.sync();
    }

    fn sync(&mut self) {
        while let Some(batch) = self.core.commit() {
            self.record(batch);
        }
    }

    fn record(&mut self, batch: MountBatch) {
        for item in batch.items {
            match item {
                MountItem::Create { id, kind } => {
                    self.kinds.insert(id, kind);
                }
                MountItem::ViewProps { id, props } => {
                    if let Some(test_id) = props.test_id {
                        self.node_test_ids.insert(id, test_id.to_string());
                    } else {
                        self.node_test_ids.remove(&id);
                    }
                    if let Some(label) = props.accessibility.label {
                        self.labels.insert(id, label.to_string());
                    }
                    self.roles.insert(id, props.accessibility.role);
                    if props.accessibility.state.disabled {
                        self.disabled_nodes.insert(id);
                    } else {
                        self.disabled_nodes.remove(&id);
                    }
                }
                MountItem::Insert { parent, child, .. } => {
                    self.parents.insert(child, parent);
                    self.attached.insert(child);
                }
                MountItem::Remove { id } => {
                    self.attached.remove(&id);
                }
                MountItem::Frame { id, frame } => {
                    self.frames.insert(id, frame);
                }
                MountItem::ViewStyle { id, style } => {
                    if style.hidden {
                        self.hidden.insert(id);
                    } else {
                        self.hidden.remove(&id);
                    }
                    self.backgrounds.insert(id, style.background_color.0);
                    self.opacities.insert(id, style.opacity);
                }
                MountItem::ScrollConfig { id, horizontal, .. } => {
                    if horizontal {
                        self.horizontal_scrolls.insert(id);
                    } else {
                        self.horizontal_scrolls.remove(&id);
                    }
                }
                MountItem::Text { id, text, .. } => {
                    self.texts.insert(id, text.text.clone());
                    self.text_spans.insert(
                        id,
                        text.spans
                            .iter()
                            .map(|span| {
                                (
                                    span.style.color,
                                    span.style.font_size.0,
                                    span.style.font_weight,
                                )
                            })
                            .collect(),
                    );
                }
                MountItem::Delete { id } => {
                    self.frames.remove(&id);
                    self.parents.remove(&id);
                    self.attached.remove(&id);
                    self.hidden.remove(&id);
                    self.horizontal_scrolls.remove(&id);
                    self.node_test_ids.remove(&id);
                    self.texts.remove(&id);
                    self.labels.remove(&id);
                    self.backgrounds.remove(&id);
                    self.kinds.remove(&id);
                    self.roles.remove(&id);
                    self.disabled_nodes.remove(&id);
                    self.opacities.remove(&id);
                    self.text_spans.remove(&id);
                }
                _ => {}
            }
        }
        self.ids.clear();
        for (&id, test_id) in &self.node_test_ids {
            if !self.attached.contains(&id) || !self.is_visible(id) {
                continue;
            }
            if let Some(previous) = self.ids.insert(test_id.clone(), id)
                && previous != id
                && !SHARED_TEST_IDS.contains(&test_id.as_str())
            {
                panic!("duplicate mounted test_id {test_id:?} on nodes {previous:?} and {id:?}");
            }
        }
    }

    fn press(&mut self, test_id: &str) {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        assert!(
            self.core
                .component_event(id, EventKind::Press, &EventPayload::None),
            "node {test_id} did not handle press"
        );
        self.sync();
    }

    fn type_text(&mut self, test_id: &str, text: &str) {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        assert!(
            self.core.component_event(
                id,
                EventKind::ChangeText,
                &EventPayload::Text {
                    text: text.to_owned(),
                    count: 1,
                },
            ),
            "node {test_id} did not handle text input"
        );
        self.sync();
    }

    fn set_viewport(&mut self, width: f32, height: f32) {
        self.core.set_viewport(size(px(width), px(height)));
        self.sync();
    }

    fn frame(&self, test_id: &str) -> Bounds<Points> {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        let Some(&frame) = self.frames.get(&id) else {
            panic!("missing frame for test_id {test_id}");
        };
        frame
    }

    fn is_visible(&self, id: NodeId) -> bool {
        let mut current = id;
        loop {
            if self.hidden.contains(&current) {
                return false;
            }
            let Some(parent) = self.parents.get(&current).copied() else {
                return true;
            };
            if !self.attached.contains(&current) {
                return false;
            }
            current = parent;
        }
    }

    fn absolute_frame(&self, test_id: &str) -> Bounds<Points> {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        let Some(mut frame) = self.frames.get(&id).copied() else {
            panic!("missing frame for test_id {test_id}");
        };
        let mut current = id;
        while let Some(parent) = self.parents.get(&current).copied() {
            if let Some(parent_frame) = self.frames.get(&parent) {
                frame.origin.x += parent_frame.origin.x;
                frame.origin.y += parent_frame.origin.y;
            }
            current = parent;
        }
        frame
    }

    fn has(&self, test_id: &str) -> bool {
        self.ids.contains_key(test_id)
    }

    /// Visible nodes whose test id starts with `prefix`.
    fn mounted(&self, prefix: &str) -> usize {
        self.ids.keys().filter(|id| id.starts_with(prefix)).count()
    }

    fn label(&self, test_id: &str) -> String {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        self.labels.get(&id).cloned().unwrap_or_default()
    }

    fn text(&self, test_id: &str) -> String {
        let Some(&id) = self.ids.get(test_id) else {
            panic!("missing node for test_id {test_id}");
        };
        self.texts.get(&id).cloned().unwrap_or_else(|| {
            let mut text = String::new();
            self.descendant_text(id, &mut text);
            text
        })
    }

    /// Collects the text of a wrapper node's descendants when the test ID names a view.
    fn descendant_text(&self, id: NodeId, text: &mut String) {
        for (&child, &parent) in &self.parents {
            if parent != id {
                continue;
            }
            if let Some(value) = self.texts.get(&child) {
                text.push_str(value);
            }
            self.descendant_text(child, text);
        }
    }

    fn absolute_frames_with_prefix(&self, prefix: &str) -> Vec<(String, Bounds<Points>)> {
        let mut frames = self
            .node_test_ids
            .iter()
            .filter(|(_, test_id)| test_id.starts_with(prefix))
            .filter(|&(&id, test_id)| self.ids.get(test_id).is_some_and(|&visible| visible == id))
            .map(|(&_, test_id)| (test_id.clone(), self.absolute_frame(test_id)))
            .collect::<Vec<_>>();
        frames.sort_by(|(first_id, first), (second_id, second)| {
            first
                .origin
                .y
                .0
                .total_cmp(&second.origin.y.0)
                .then_with(|| first.origin.x.0.total_cmp(&second.origin.x.0))
                .then_with(|| first_id.cmp(second_id))
        });
        frames
    }

    /// Whether `id` sits inside a horizontally scrollable viewport, where
    /// content is allowed to be wider than the window.
    fn inside_horizontal_scroll(&self, mut id: NodeId) -> bool {
        while let Some(&parent) = self.parents.get(&id) {
            if self.horizontal_scrolls.contains(&parent) {
                return true;
            }
            id = parent;
        }
        false
    }

    fn assert_prefix_within_viewport(&self, prefix: &str, viewport_width: f32) {
        let frames = self.absolute_frames_with_prefix(prefix);
        assert!(
            !frames.is_empty(),
            "expected at least one visible node with prefix '{prefix}'"
        );
        let mut seen = HashSet::new();
        for (test_id, frame) in &frames {
            assert!(seen.insert(test_id.clone()), "duplicate test_id {test_id}");
            if self
                .ids
                .get(test_id)
                .is_some_and(|&id| self.inside_horizontal_scroll(id))
            {
                continue;
            }
            let right = frame.origin.x.0 + frame.size.width.0;
            assert!(
                frame.origin.x.0 >= -0.5 && right <= viewport_width + 1.0,
                "node {test_id} overflows viewport width {viewport_width}: x={}, right={right}",
                frame.origin.x.0
            );
        }
    }

    fn visible_texts(&self) -> Vec<String> {
        self.texts
            .iter()
            .filter(|&(&id, _)| self.attached.contains(&id) && self.is_visible(id))
            .map(|(_, value)| value.clone())
            .collect()
    }

    fn assert_no_technical_jargon(&self, label: &str) {
        const FORBIDDEN_PLAYER_JARGON: [&str; 12] = [
            "goodKey",
            "内部 ID",
            "SQLite",
            "DPAPI",
            "已缓存图片",
            "按需懒加载",
            "离线占位",
            "GOOD",
            "GUID",
            "普通启动",
            "补签",
            "保底上限",
        ];
        for text in self.visible_texts() {
            for jargon in FORBIDDEN_PLAYER_JARGON {
                assert!(
                    !text.contains(jargon),
                    "{label}: player-facing text leaked technical jargon '{jargon}': {text}"
                );
            }
        }
    }

    /// Visible nodes whose resolved background is the primary action fill.
    ///
    /// `primary_button` and the few direct `PRIMARY_BG` action buttons are the
    /// only places the palette uses this fill, so matching the resolved token
    /// counts primary actions without depending on per-page test-id naming.
    fn primary_action_nodes(&self) -> Vec<String> {
        let fills = [
            Color::from(PRIMARY_BG.light).0,
            Color::from(PRIMARY_BG.dark).0,
        ];
        let mut nodes = self
            .backgrounds
            .iter()
            .filter(|(id, color)| fills.contains(color) && self.is_visible(**id))
            .map(|(&id, _)| {
                self.node_test_ids
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| format!("node-{id}"))
            })
            .collect::<Vec<_>>();
        nodes.sort();
        nodes
    }

    fn assert_single_primary_action(&self, label: &str) {
        let primaries = self.primary_action_nodes();
        assert!(
            primaries.len() <= 1,
            "{label}: single screen must hold at most one primary action, found {primaries:?}"
        );
    }

    fn node_absolute_frame(&self, id: NodeId) -> Option<Bounds<Points>> {
        let mut frame = *self.frames.get(&id)?;
        let mut current = id;
        while let Some(parent) = self.parents.get(&current).copied() {
            if let Some(parent_frame) = self.frames.get(&parent) {
                frame.origin.x += parent_frame.origin.x;
                frame.origin.y += parent_frame.origin.y;
            }
            current = parent;
        }
        Some(frame)
    }

    fn is_disabled_subtree(&self, mut id: NodeId) -> bool {
        loop {
            if self.disabled_nodes.contains(&id) {
                return true;
            }
            let Some(parent) = self.parents.get(&id).copied() else {
                return false;
            };
            id = parent;
        }
    }

    fn effective_opacity(&self, mut id: NodeId) -> f32 {
        let mut opacity = 1.0_f32;
        loop {
            opacity *= self.opacities.get(&id).copied().unwrap_or(1.0);
            let Some(parent) = self.parents.get(&id).copied() else {
                return opacity;
            };
            id = parent;
        }
    }

    fn inside_test_id(&self, mut id: NodeId, target_test_id: &str) -> bool {
        loop {
            if self
                .node_test_ids
                .get(&id)
                .is_some_and(|test_id| test_id == target_test_id)
            {
                return true;
            }
            let Some(parent) = self.parents.get(&id).copied() else {
                return false;
            };
            id = parent;
        }
    }

    fn descendant_plain_text(&self, id: NodeId, text: &mut String) {
        if let Some(value) = self.texts.get(&id) {
            text.push_str(value);
        }
        self.descendant_text(id, text);
    }

    fn effective_bg(&self, id: NodeId, dark: bool, include_opacity: bool) -> (f32, f32, f32) {
        fn color_to_rgba(color: Color) -> (f32, f32, f32, f32) {
            let (r, g, b, a) = color.to_f64();
            #[expect(
                clippy::cast_possible_truncation,
                reason = "color channels map directly to f32 for WCAG luminance math"
            )]
            (r as f32, g as f32, b as f32, a as f32)
        }
        fn blend_over(dst: (f32, f32, f32), src: (f32, f32, f32, f32)) -> (f32, f32, f32) {
            let a = src.3.clamp(0.0, 1.0);
            (
                dst.0 * (1.0 - a) + src.0 * a,
                dst.1 * (1.0 - a) + src.1 * a,
                dst.2 * (1.0 - a) + src.2 * a,
            )
        }
        let mut chain = Vec::new();
        let mut current = Some(id);
        while let Some(node) = current {
            chain.push(node);
            current = self.parents.get(&node).copied();
        }
        chain.reverse();
        let paper = color_to_rgba(Color::from(if dark { PAPER.dark } else { PAPER.light }));
        let mut bg = (paper.0, paper.1, paper.2);
        for ancestor in chain {
            if let Some(&raw) = self.backgrounds.get(&ancestor) {
                let (r, g, b, a) = color_to_rgba(Color(raw));
                if a > 0.0 {
                    let op = if include_opacity {
                        self.opacities.get(&ancestor).copied().unwrap_or(1.0)
                    } else {
                        1.0
                    };
                    bg = blend_over(bg, (r, g, b, a * op));
                }
            }
        }
        bg
    }

    fn rgb_contrast_ratio(fg: (f32, f32, f32), bg: (f32, f32, f32)) -> f32 {
        fn luminance(rgb: (f32, f32, f32)) -> f32 {
            fn linear(c: f32) -> f32 {
                if c <= 0.040_45 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            }
            0.2126 * linear(rgb.0) + 0.7152 * linear(rgb.1) + 0.0722 * linear(rgb.2)
        }
        let l1 = luminance(fg);
        let l2 = luminance(bg);
        let (lighter, darker) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (lighter + 0.05) / (darker + 0.05)
    }

    fn assert_rendered_text_contrast(&self, label: &str, dark: bool) {
        for (&id, kind) in &self.kinds {
            if *kind != ViewKind::Text || !self.attached.contains(&id) || !self.is_visible(id) {
                continue;
            }
            let Some(frame) = self.node_absolute_frame(id) else {
                continue;
            };
            if frame.size.width.0 <= 0.0 || frame.size.height.0 <= 0.0 {
                continue;
            }
            let Some(text_value) = self.texts.get(&id) else {
                continue;
            };
            if text_value.trim().is_empty() {
                continue;
            }
            let opacity = self.effective_opacity(id);
            if opacity <= 0.01 {
                continue;
            }
            let disabled = self.is_disabled_subtree(id);
            let bg = self.effective_bg(id, dark, !disabled);
            let Some(spans) = self.text_spans.get(&id) else {
                continue;
            };
            for &(fg_color, font_size, font_weight) in spans {
                let (fg_r, fg_g, fg_b, fg_a) = fg_color.to_f64();
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "text color alpha maps cleanly to f32 for WCAG blending"
                )]
                let fg_a = (fg_a as f32).clamp(0.0, 1.0);
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "text color channels map cleanly to f32 for WCAG blending"
                )]
                let fg = (
                    bg.0 * (1.0 - fg_a) + (fg_r as f32) * fg_a,
                    bg.1 * (1.0 - fg_a) + (fg_g as f32) * fg_a,
                    bg.2 * (1.0 - fg_a) + (fg_b as f32) * fg_a,
                );
                let ratio = Self::rgb_contrast_ratio(fg, bg);
                let large = font_size >= 18.0 || (font_size >= 14.0 && font_weight >= 700);
                let min_ratio = if disabled || opacity < 0.99 {
                    2.5
                } else if large {
                    3.0
                } else {
                    4.5
                };
                assert!(
                    ratio >= min_ratio,
                    "{label}: text contrast {ratio:.2}:1 < {min_ratio:.1}:1 for {:?} (test_id={:?}, bg={bg:?}, fg={fg:?}, disabled={disabled})",
                    text_value,
                    self.node_test_ids.get(&id)
                );
            }
        }
    }

    fn is_non_compact_button_id(test_id: &str) -> bool {
        test_id.starts_with("nav-")
            || test_id.contains("-toggle")
            || test_id.contains("-card")
            || test_id.starts_with("achievement-collection-")
            || test_id.starts_with("achievement-row-")
            || test_id.starts_with("encyclopedia-card-")
            || test_id.starts_with("encyclopedia-result-")
            || test_id.starts_with("encyclopedia-search-expand-")
            || test_id.starts_with("roster-card-")
            || test_id.starts_with("plugin-card-")
            || test_id.starts_with("home-preset-")
            || test_id.starts_with("candidate-")
            || test_id.starts_with("account-candidate-")
            || test_id.starts_with("growth-plan-")
    }

    fn assert_no_stretched_buttons(&self, label: &str, viewport_width: f32) {
        if viewport_width < 1000.0 {
            return;
        }
        for (&id, &role) in &self.roles {
            if role != AccessibilityRole::Button
                || !self.attached.contains(&id)
                || !self.is_visible(id)
                || self.inside_test_id(id, "launcher-sidebar")
            {
                continue;
            }
            let test_id = self.node_test_ids.get(&id).map_or("", String::as_str);
            if Self::is_non_compact_button_id(test_id) && test_id != "achievement-batch-toggle" {
                continue;
            }
            let Some(frame) = self.node_absolute_frame(id) else {
                continue;
            };
            let mut text = String::new();
            self.descendant_plain_text(id, &mut text);
            let trimmed = text.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 16 {
                continue;
            }
            assert!(
                frame.size.width.0 < 360.0,
                "{label}: compact button stretched to {}px (test_id={test_id:?}, text={trimmed:?})",
                frame.size.width.0
            );
        }
    }

    fn assert_bounded_inputs(&self, label: &str) {
        for (&id, &kind) in &self.kinds {
            if kind != ViewKind::Input || !self.attached.contains(&id) || !self.is_visible(id) {
                continue;
            }
            let Some(frame) = self.node_absolute_frame(id) else {
                continue;
            };
            let test_id = self.node_test_ids.get(&id).map_or("", String::as_str);
            let max_allowed = if test_id.ends_with("-search") {
                360.0
            } else {
                560.0
            };
            assert!(
                frame.size.width.0 <= max_allowed + 1.0,
                "{label}: input width {}px exceeds {max_allowed}px limit (test_id={test_id:?})",
                frame.size.width.0
            );
        }
    }

    fn assert_no_long_eyebrow_copy(&self, label: &str) {
        for (&id, &kind) in &self.kinds {
            if kind != ViewKind::Text || !self.attached.contains(&id) || !self.is_visible(id) {
                continue;
            }
            let Some(spans) = self.text_spans.get(&id) else {
                continue;
            };
            let is_eyebrow = spans.iter().any(|&(_, size, _)| size <= 11.5);
            if !is_eyebrow {
                continue;
            }
            let Some(text) = self.texts.get(&id) else {
                continue;
            };
            let len = text.trim().chars().count();
            assert!(
                len <= 32,
                "{label}: eyebrow text ({len} chars > 32) used for paragraph copy (test_id={:?}, text={text:?})",
                self.node_test_ids.get(&id)
            );
        }
    }

    fn expected_page_max_width(nav_test_id: &str) -> f32 {
        match nav_test_id {
            "nav-settings" => genshin_go_ui::spacing::CONTENT_NARROW_MAX_WIDTH,
            "nav-wishes" | "nav-inventory" | "nav-achievements" | "nav-encyclopedia" => {
                genshin_go_ui::spacing::CONTENT_WIDE_MAX_WIDTH
            }
            _ => genshin_go_ui::spacing::CONTENT_MAX_WIDTH,
        }
    }

    /// Puts the topbar in the requested theme and requires the toggle to
    /// report it, so a dropped press fails where it happened.
    fn set_dark(&mut self, dark: bool) {
        if (self.label("launcher-theme-toggle") == "切换浅色模式") != dark {
            self.press("launcher-theme-toggle");
        }
        assert_eq!(
            self.label("launcher-theme-toggle") == "切换浅色模式",
            dark,
            "theme toggle did not reach dark={dark}"
        );
    }

    /// Puts the topbar in the requested sidebar state and requires the
    /// toggle's label (and its `expanded` accessibility state) to report it.
    fn set_sidebar_collapsed(&mut self, collapsed: bool) {
        if (self.label("launcher-sidebar-toggle") == "展开侧栏") != collapsed {
            self.press("launcher-sidebar-toggle");
        }
        assert_eq!(
            self.label("launcher-sidebar-toggle") == "展开侧栏",
            collapsed,
            "sidebar toggle did not reach collapsed={collapsed}"
        );
    }

    /// Checks the structural sidebar contract instead of one pixel width:
    /// the toggle reports the state, the content starts at the sidebar's
    /// right edge and fills the window, and collapsing strictly narrows the
    /// sidebar while widening content. `expanded` carries the width pair seen
    /// in the expanded state of the current viewport.
    fn assert_sidebar_contract(
        &self,
        label: &str,
        viewport_width: f32,
        collapsed: bool,
        expanded: &mut Option<(f32, f32)>,
    ) {
        self.assert_sidebar_fills_viewport(label, viewport_width);
        let sidebar = self.absolute_frame("launcher-sidebar");
        let content = self.absolute_frame("launcher-content");
        if collapsed {
            let (expanded_sidebar, expanded_content) = expanded.unwrap_or_else(|| {
                panic!("{label}: the expanded state must be measured before the collapsed one")
            });
            assert!(
                sidebar.size.width.0 < expanded_sidebar,
                "{label}: collapsing must narrow the sidebar: {} vs {expanded_sidebar}",
                sidebar.size.width.0
            );
            assert!(
                content.size.width.0 > expanded_content,
                "{label}: collapsing must widen content: {} vs {expanded_content}",
                content.size.width.0
            );
        } else {
            *expanded = Some((sidebar.size.width.0, content.size.width.0));
        }
    }

    /// Checks that the sidebar is a navigation column that the content
    /// follows with no gap or overlap, and that both fill the window width.
    fn assert_sidebar_fills_viewport(&self, label: &str, viewport_width: f32) {
        assert_eq!(self.label("launcher-sidebar"), "主导航");
        let sidebar = self.absolute_frame("launcher-sidebar");
        let content = self.absolute_frame("launcher-content");
        assert!(
            sidebar.size.width.0 > 0.0 && sidebar.size.height.0 > 0.0,
            "{label}: empty sidebar {sidebar:?}"
        );
        assert!(
            content.size.width.0 > 0.0 && content.size.height.0 > 0.0,
            "{label}: empty content {content:?}"
        );
        assert!(
            content.origin.x.0 >= sidebar.size.width.0
                && content.origin.x.0 - sidebar.size.width.0 <= 1.0,
            "{label}: content must follow the sidebar's right edge (a 1px separator at most): \
             sidebar={sidebar:?}, content={content:?}"
        );
        assert!(
            (content.origin.x.0 + content.size.width.0 - viewport_width).abs() <= 0.5,
            "{label}: sidebar and content must fill {viewport_width}px: sidebar={sidebar:?}, content={content:?}"
        );
    }

    fn assert_page_ui_contract(
        &mut self,
        nav_test_id: &str,
        expected_title: &str,
        content_prefix: &str,
        data_state: PageDataState,
    ) {
        self.press(nav_test_id);
        let title = self.text("launcher-page-title");
        assert!(
            title.contains(expected_title),
            "{nav_test_id}: expected title '{expected_title}', got '{title}'"
        );

        // Normalize to the default appearance before walking the matrix.
        self.set_dark(false);
        self.set_sidebar_collapsed(false);

        for (width, height) in [(1920.0, 1080.0), (1040.0, 720.0), (760.0, 600.0)] {
            self.set_viewport(width, height);
            // Sidebar/content widths of the expanded state in this viewport:
            // the collapsed state must shrink the sidebar and widen content,
            // without fixing either to a pixel value the contract does not own.
            let mut expanded = None;
            for dark in [false, true] {
                self.set_dark(dark);
                for collapsed in [false, true] {
                    self.set_sidebar_collapsed(collapsed);
                    let label = format!(
                        "{nav_test_id} {width}x{height} dark={dark} collapsed={collapsed} {data_state:?}"
                    );
                    self.assert_sidebar_contract(&label, width, collapsed, &mut expanded);
                    self.assert_prefix_within_viewport(content_prefix, width);
                    self.assert_prefix_within_viewport("launcher-", width);
                    let max_width = Self::expected_page_max_width(nav_test_id);
                    assert!(
                        self.has("launcher-page-shell"),
                        "{label}: missing launcher-page-shell"
                    );
                    let content = self.absolute_frame("launcher-content");
                    let shell = self.absolute_frame("launcher-page-shell");
                    assert!(
                        shell.size.width.0 <= max_width + 1.0,
                        "{label}: launcher-page-shell width {} > max_width {max_width}",
                        shell.size.width.0
                    );
                    let left_margin = shell.origin.x.0 - content.origin.x.0;
                    let right_margin = (content.origin.x.0 + content.size.width.0)
                        - (shell.origin.x.0 + shell.size.width.0);
                    assert!(
                        (left_margin - right_margin).abs() <= 2.0,
                        "{label}: launcher-page-shell not centered (left={left_margin}, right={right_margin})"
                    );
                    self.assert_no_technical_jargon(&label);
                    self.assert_single_primary_action(&label);
                    self.assert_rendered_text_contrast(&label, dark);
                    self.assert_no_stretched_buttons(&label, width);
                    self.assert_bounded_inputs(&label);
                    self.assert_no_long_eyebrow_copy(&label);
                }
            }
        }

        if data_state == PageDataState::Empty {
            // Issue #183: the tightest supported content width is 280px; with
            // the icon-only sidebar that is a 353px viewport. The matrix ends
            // dark + collapsed, so this keeps the original tightest state.
            self.set_viewport(353.0, 600.0);
            assert_eq!(
                self.label("launcher-sidebar-toggle"),
                "展开侧栏",
                "{nav_test_id}: the tightest viewport must stay icon-only"
            );
            self.assert_sidebar_fills_viewport(nav_test_id, 353.0);
            self.assert_prefix_within_viewport(content_prefix, 353.0);
            self.assert_prefix_within_viewport("launcher-", 353.0);
            self.assert_no_technical_jargon(&format!("{nav_test_id} tight narrow"));
        }

        self.set_dark(false);
        self.set_sidebar_collapsed(false);
        self.set_viewport(1040.0, 720.0);
    }
}

#[test]
fn sidebar_toggles_between_212_and_72_px_and_widens_content() -> Result<(), String> {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &[],
    )?;

    let expanded_sidebar = app.frame("launcher-sidebar");
    let expanded_content = app.frame("launcher-content");
    let expanded_settings = app.frame("launcher-sidebar-bottom");
    let expanded_home = app.frame("nav-home");

    assert!((expanded_sidebar.size.width.0 - SIDEBAR_EXPANDED_WIDTH).abs() < 0.5);
    assert!((expanded_content.size.width.0 - (1040.0 - SIDEBAR_EXPANDED_WIDTH - 1.0)).abs() < 0.5);
    assert!(expanded_settings.origin.y.0 > expanded_home.origin.y.0);

    app.press("launcher-sidebar-toggle");

    let collapsed_sidebar = app.frame("launcher-sidebar");
    let collapsed_content = app.frame("launcher-content");
    let collapsed_settings = app.frame("launcher-sidebar-bottom");

    assert!((collapsed_sidebar.size.width.0 - SIDEBAR_COLLAPSED_WIDTH).abs() < 0.5);
    assert!(
        (collapsed_content.size.width.0 - (1040.0 - SIDEBAR_COLLAPSED_WIDTH - 1.0)).abs() < 0.5
    );
    assert!(
        (collapsed_content.size.width.0
            - expanded_content.size.width.0
            - (SIDEBAR_EXPANDED_WIDTH - SIDEBAR_COLLAPSED_WIDTH))
            .abs()
            < 0.5
    );
    assert!(collapsed_settings.size.height.0 > 0.0);
    assert!(collapsed_settings.origin.y.0 > 500.0);
    Ok(())
}

#[test]
fn ten_entry_sidebar_keeps_navigation_and_settings_clear_of_content() -> Result<(), String> {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &[],
    )?;

    assert_sidebar_geometry(&app, "expanded", SIDEBAR_EXPANDED_WIDTH);
    app.press("launcher-sidebar-toggle");
    assert_sidebar_geometry(&app, "collapsed", SIDEBAR_COLLAPSED_WIDTH);

    app.set_viewport(1040.0, 520.0);
    assert_sidebar_geometry(&app, "collapsed short", SIDEBAR_COLLAPSED_WIDTH);
    app.press("launcher-sidebar-toggle");
    assert_sidebar_geometry(&app, "expanded short", SIDEBAR_EXPANDED_WIDTH);

    Ok(())
}

#[test]
fn encyclopedia_browse_grid_descends_from_four_to_two_columns() -> Result<(), String> {
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");
    assert_encyclopedia_grid(&app, 4, "wide 1320x870");

    app.set_viewport(760.0, 900.0);
    assert_encyclopedia_grid(&app, 2, "narrow 760x900");

    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn encyclopedia_search_expansion_virtualizes_the_whole_group() -> Result<(), String> {
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");
    app.type_text("encyclopedia-search", "的");

    let expand = "encyclopedia-search-expand-characters";
    assert!(
        app.has(expand),
        "expected the character group to truncate: {:?}",
        app.ids
            .keys()
            .filter(|id| id.starts_with("encyclopedia-search-"))
            .collect::<Vec<_>>()
    );
    assert!(!app.has("encyclopedia-search-rows"));
    let collapsed = app.mounted("encyclopedia-result-characters-");
    assert_eq!(collapsed, 8, "a collapsed group still shows its first page");

    app.press(expand);
    assert!(app.has("encyclopedia-search-rows"));
    let expanded = app.mounted("encyclopedia-result-characters-");
    assert!(
        expanded > collapsed && expanded <= 40,
        "the expanded group must be virtualized: collapsed={collapsed}, mounted={expanded}"
    );

    app.press(expand);
    assert!(!app.has("encyclopedia-search-rows"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn achievement_collections_page_a_bounded_sidebar_and_selector() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["100000001".to_owned()])?;
    app.press("nav-achievements");

    assert!(app.has("achievement-collection-sidebar"));
    assert!(app.has("achievement-collection-0"));
    assert!(app.has("achievement-collection-1"));
    assert!(
        app.mounted("achievement-collection-") <= 30,
        "the sidebar mounts one page of collections: {}",
        app.mounted("achievement-collection-")
    );
    assert!(
        app.text("achievement-collection-page-status")
            .contains("1 / 4")
    );

    app.press("achievement-collection-next");
    assert!(
        app.text("achievement-collection-page-status")
            .contains("2 / 4")
    );
    assert!(!app.has("achievement-collection-0"));
    app.press("achievement-collection-prev");
    assert!(app.has("achievement-collection-0"));

    app.set_viewport(480.0, 640.0);
    app.press("achievement-collection-switch-toggle");
    assert!(app.has("achievement-selector-next"));
    app.press("achievement-selector-next");
    assert!(
        app.text("achievement-selector-page-status")
            .contains("2 / 4")
    );
    Ok(())
}

#[test]
fn encyclopedia_search_results_and_detail_columns_fit_wide_and_narrow_windows() -> Result<(), String>
{
    let mut wide = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    wide.press("nav-encyclopedia");
    assert_encyclopedia_search_row(&mut wide, "wide 1320x870");
    assert_encyclopedia_detail_columns(&mut wide, "wide 1320x870")?;
    drop(wide);

    let mut narrow = LayoutHarness::open(760.0, 900.0, Vec::new(), None, &[])?;
    narrow.press("nav-encyclopedia");
    assert_encyclopedia_search_row(&mut narrow, "narrow 760x900");
    assert_encyclopedia_detail_columns(&mut narrow, "narrow 760x900")?;

    Ok(())
}

#[test]
fn settings_underline_tabs_stay_aligned_across_widths_sidebar_states_and_themes()
-> Result<(), String> {
    for (width, height, label) in [(1040.0, 720.0, "wide 1040"), (760.0, 720.0, "narrow 760")] {
        let mut app = LayoutHarness::open(width, height, Vec::new(), None, &[])?;
        app.press("nav-settings");
        let light_expanded = assert_settings_tabs(&app, &format!("{label} light expanded"));

        app.press("launcher-sidebar-toggle");
        let light_collapsed = assert_settings_tabs(&app, &format!("{label} light collapsed"));

        app.press("launcher-theme-toggle");
        let dark_collapsed = assert_settings_tabs(&app, &format!("{label} dark collapsed"));

        app.press("launcher-sidebar-toggle");
        let dark_expanded = assert_settings_tabs(&app, &format!("{label} dark expanded"));

        assert_same_tab_geometry(&light_expanded, &dark_expanded, "expanded theme", true);
        assert_same_tab_geometry(&light_collapsed, &dark_collapsed, "collapsed theme", true);
        assert_same_tab_geometry(&light_expanded, &light_collapsed, "sidebar state", false);
        app.assert_prefix_within_viewport("settings-", width);
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn seed_app_update_ready_state(db: &LocalDb) -> Result<(), String> {
    let updates = db.app_data().root().join("updates");
    let rollback_dir = updates.join("rollback");
    std::fs::create_dir_all(&rollback_dir).map_err(|error| error.to_string())?;
    let archive = updates.join("1.0.1.zip");
    std::fs::write(&archive, b"archive").map_err(|error| error.to_string())?;
    let rollback = rollback_dir.join("Genshin-Go-0.9.9.zip");
    std::fs::write(&rollback, b"rollback").map_err(|error| error.to_string())?;
    let hex = |byte: char| std::iter::repeat_n(byte, 64).collect::<String>();
    let state = serde_json::json!({
        "phase": "ready",
        "last_check_at": 1_800_000_000_i64,
        "version": "1.0.1",
        "notes": "一、更新内容\n二、修复问题\n三、体验优化\n四、界面调整\n五、性能改进\n六、已知问题\n七、更多说明",
        "total_bytes": 12_345_678_u64,
        "downloaded_bytes": 12_345_678_u64,
        "downloaded_version": "1.0.1",
        "downloaded_path": archive.to_string_lossy(),
        "sha256": hex('a'),
        "previous_version": "0.9.9",
        "rollback_path": rollback.to_string_lossy(),
        "rollback_sha256": hex('b'),
    });
    std::fs::write(
        updates.join("state.json"),
        serde_json::to_vec(&state).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

#[cfg(target_os = "windows")]
fn assert_update_tab_layout(app: &LayoutHarness, width: f32, label: &str) {
    assert_settings_tabs(app, label);
    app.assert_prefix_within_viewport("update-", width);
    app.assert_prefix_within_viewport("settings-", width);
}

#[cfg(target_os = "windows")]
#[test]
fn update_tab_cards_fit_wide_narrow_themes_and_sidebar_states() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared(1040.0, 900.0, Vec::new(), None, |db| {
        seed_app_update_ready_state(db)
    })?;
    app.press("nav-settings");
    app.press("settings-tab-update");

    assert!(
        app.text("update-status").starts_with("版本 1.0.1 已下载"),
        "seeded ready state must surface in the status row: {}",
        app.text("update-status")
    );
    assert!(app.has("update-install"));
    assert!(app.has("update-install-on-quit"));
    assert!(app.has("update-skip"));
    app.press("update-notes-toggle");
    assert!(app.has("update-notes"));
    assert!(app.text("update-notes").contains("一、更新内容"));
    assert!(
        app.text("update-notes").lines().count() <= 6,
        "notes must stay within six lines"
    );
    assert!(app.has("update-rollback"));
    app.press("update-rollback");
    assert!(app.has("update-rollback-dialog"));
    app.press("update-rollback-cancel");
    assert!(!app.has("update-rollback-dialog"));

    for (width, height) in [(1040.0, 900.0), (760.0, 720.0)] {
        app.set_viewport(width, height);
        app.press("settings-tab-update");
        assert_update_tab_layout(&app, width, &format!("{width} light expanded"));
        app.press("launcher-sidebar-toggle");
        assert_update_tab_layout(&app, width, &format!("{width} light collapsed"));
        app.press("launcher-theme-toggle");
        assert_update_tab_layout(&app, width, &format!("{width} dark collapsed"));
        app.press("launcher-sidebar-toggle");
        assert_update_tab_layout(&app, width, &format!("{width} dark expanded"));
        app.press("launcher-theme-toggle");
    }
    Ok(())
}

#[test]
fn narrow_window_crops_home_landscape_first_and_keeps_ordinary_launch_usable() -> Result<(), String>
{
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &[],
    )?;
    let wide_copy = app.frame("launcher-home-copy");
    let wide_landscape = app.frame("launcher-home-landscape");
    assert!(wide_landscape.size.width.0 > 400.0);
    assert!(wide_copy.size.width.0 >= 236.0);

    app.set_viewport(520.0, 640.0);
    let narrow_copy = app.frame("launcher-home-copy");
    let narrow_landscape = app.frame("launcher-home-landscape");
    let launch_button = app.frame("launcher-ordinary-launch");
    assert!(narrow_landscape.size.width.0 < 80.0);
    assert!(narrow_copy.size.width.0 >= 236.0);
    assert!(launch_button.size.width.0 > 0.0);
    assert!(launch_button.size.height.0 > 0.0);
    assert!(
        launch_button.origin.x.0 + launch_button.size.width.0 <= narrow_copy.size.width.0 + 1.0
    );

    app.set_viewport(420.0, 640.0);
    let tight_copy = app.frame("launcher-home-copy");
    let tight_landscape = app.frame("launcher-home-landscape");
    let tight_launch = app.frame("launcher-ordinary-launch");
    assert!(tight_landscape.size.width.0 <= 1.0);
    assert!(tight_copy.size.width.0 > 150.0);
    assert!(tight_launch.size.width.0 > 0.0);
    assert!(tight_launch.origin.x.0 + tight_launch.size.width.0 <= tight_copy.size.width.0 + 1.0);
    Ok(())
}

#[test]
fn narrow_window_wraps_long_directory_path_without_horizontal_overflow() -> Result<(), String> {
    let long_path = PathBuf::from(
        r"D:\Games\原神中文目录\GenshinImpactInstallationWithALongFolderName\Genshin Impact Game",
    );
    let app = LayoutHarness::open(520.0, 640.0, vec![long_path], None, &[])?;

    let copy = app.frame("launcher-home-copy");
    let path_frame = app.frame("launcher-home-candidate-path");

    assert!(path_frame.size.width.0 > 0.0);
    assert!(path_frame.size.width.0 <= copy.size.width.0 + 1.0);
    assert!(path_frame.size.height.0 > 28.0);
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn data_pages_reflow_controls_when_window_narrows() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["100000001".to_owned()])?;
    app.press("nav-achievements");

    let wide_row = app.frame("achievement-row-80001");
    let wide_content = app.frame("launcher-content");
    assert!(wide_row.size.width.0 > 0.0);
    assert!(wide_row.size.width.0 <= wide_content.size.width.0 + 1.0);

    app.set_viewport(480.0, 640.0);
    let narrow_row = app.frame("achievement-row-80001");
    let narrow_content = app.frame("launcher-content");
    assert!(narrow_row.size.width.0 <= narrow_content.size.width.0 + 1.0);
    assert!(
        narrow_row.size.height.0 >= wide_row.size.height.0,
        "achievement row must keep its content readable at narrow width (wide={}, narrow={})",
        wide_row.size.height.0,
        narrow_row.size.height.0
    );

    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn encyclopedia_cards_fit_the_content_and_survive_category_and_theme_changes() -> Result<(), String>
{
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");

    let content = app.frame("launcher-content");
    let list = app.frame("encyclopedia-list");
    assert_within_width(list, content, "wide encyclopedia list");
    assert_within_width(
        app.frame("encyclopedia-card-characters-aether"),
        list,
        "wide encyclopedia card",
    );

    app.press("encyclopedia-tab-weapons");
    let weapons_card = app.frame("encyclopedia-card-weapons-absolution");
    assert!(weapons_card.size.width.0 > 0.0 && weapons_card.size.height.0 > 0.0);

    app.press("launcher-theme-toggle");
    assert!(
        app.frame("encyclopedia-card-weapons-absolution")
            .size
            .height
            .0
            > 0.0
    );

    app.set_viewport(760.0, 900.0);
    let content = app.frame("launcher-content");
    let list = app.frame("encyclopedia-list");
    assert_within_width(list, content, "narrow encyclopedia list");
    assert_within_width(
        app.frame("encyclopedia-card-weapons-absolution"),
        list,
        "narrow encyclopedia card",
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn encyclopedia_trial_multipliers_and_detail_stack_follow_the_selected_level() -> Result<(), String>
{
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");

    app.type_text("encyclopedia-search", "胡桃");
    assert!(
        app.has("encyclopedia-result-characters-hutao"),
        "missing HuTao search result"
    );
    app.press("encyclopedia-result-characters-hutao");
    assert!(app.has("encyclopedia-detail-characters-hutao"));
    let level_one_hp = app.text("encyclopedia-stat-hp");
    assert!(!level_one_hp.is_empty(), "missing level-one HP value");

    app.press("encyclopedia-level-90");
    assert!(app.text("encyclopedia-stats-status").contains("等级 90"));
    let level_max_hp = app.text("encyclopedia-stat-hp");
    assert_ne!(level_one_hp, level_max_hp, "level 90 must change HP");

    app.press("encyclopedia-talent-level-10");
    assert!(app.has("encyclopedia-detail-talents"));

    // Opening a cost material keeps the character on the detail stack.
    app.press("encyclopedia-material-link-ascend1-silkflower");
    assert!(app.has("encyclopedia-detail-materials-silkflower"));
    app.press("encyclopedia-detail-back");
    assert!(app.has("encyclopedia-detail-characters-hutao"));
    app.press("encyclopedia-detail-back");
    assert!(app.has("encyclopedia-search-results"));

    app.press("encyclopedia-search-clear");
    app.type_text("encyclopedia-search", "护摩之杖");
    app.press("encyclopedia-result-weapons-staffofhoma");
    assert!(app.has("encyclopedia-detail-weapons-staffofhoma"));
    app.press("encyclopedia-refinement-5");
    assert!(
        app.text("encyclopedia-refinement-description")
            .contains("40%"),
        "missing rank-five refinement description"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn achievement_collections_fold_into_a_switch_bar_when_window_narrows() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["100000001".to_owned()])?;
    app.press("nav-achievements");

    assert!(app.has("achievement-collection-sidebar"));
    assert!(!app.has("achievement-collection-switch"));
    let content = app.frame("launcher-content");
    let sidebar = app.frame("achievement-collection-sidebar");
    assert!(sidebar.size.width.0 > 0.0);
    assert!(sidebar.origin.x.0 + sidebar.size.width.0 <= content.size.width.0 + 1.0);

    app.set_viewport(480.0, 640.0);
    assert!(!app.has("achievement-collection-sidebar"));
    assert!(app.has("achievement-collection-switch"));
    let content = app.frame("launcher-content");
    let switch = app.frame("achievement-collection-switch");
    assert!(switch.size.width.0 <= content.size.width.0 + 1.0);

    app.press("achievement-collection-switch-toggle");
    assert!(app.has("achievement-collection-1"));
    app.press("achievement-collection-1");
    assert!(!app.has("achievement-collection-1"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn wish_overview_displays_pools_side_by_side_and_reflows_when_narrow() -> Result<(), String> {
    let wishes: Vec<crate::wishes::archive::Wish> = serde_json::from_str(
        r#"[
            {"id":"1","time":"2025-10-09 08:00:00","item_id":"10000002","name":"神里绫华","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"角色"},
            {"id":"2","time":"2025-10-09 08:01:00","item_id":"11401","name":"西风剑","gacha_type":"302","uigf_gacha_type":"302","rank_type":"4","item_type":"武器"},
            {"id":"3","time":"2025-10-09 08:02:00","item_id":"10000021","name":"安柏","gacha_type":"200","uigf_gacha_type":"200","rank_type":"4","item_type":"角色"},
            {"id":"4","time":"2025-10-09 08:03:00","item_id":"10000003","name":"琴","gacha_type":"500","uigf_gacha_type":"500","rank_type":"5","item_type":"角色"}
        ]"#,
    )
    .map_err(|error| error.to_string())?;
    let mut app = LayoutHarness::open_prepared(1280.0, 720.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        let plan = crate::wishes::store::plan("100000001", &wishes, &[]);
        db.write(|tx| crate::wishes::store::insert(tx, &plan))
    })?;
    app.press("nav-wishes");

    let standard = app.frame("wish-pool-standard");
    let character = app.frame("wish-pool-character");
    let weapon = app.frame("wish-pool-weapon");
    let chronicled = app.frame("wish-pool-chronicled");
    for frame in [standard, character, weapon, chronicled] {
        assert!(frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0);
    }
    assert!(
        character.origin.x.0 > standard.origin.x.0
            && weapon.origin.x.0 > character.origin.x.0
            && chronicled.origin.x.0 > weapon.origin.x.0
            && (character.origin.y.0 - standard.origin.y.0).abs() < 1.0
            && (weapon.origin.y.0 - standard.origin.y.0).abs() < 1.0
            && (chronicled.origin.y.0 - standard.origin.y.0).abs() < 1.0,
        "expected ordered side-by-side pool cards at 1280x720: standard={standard:?}, character={character:?}, weapon={weapon:?}, chronicled={chronicled:?}"
    );
    for test_id in [
        "wish-pool-standard-progress",
        "wish-pool-character-progress",
        "wish-pool-weapon-progress",
        "wish-pool-chronicled-progress",
    ] {
        let progress = app.frame(test_id);
        assert!(
            progress.size.width.0 > 0.0
                && progress.size.height.0 > 0.0
                && progress.size.height.0 <= crate::wishes::PROGRESS_MAX_HEIGHT + 1.0,
            "expected a bounded progress scroll for {test_id}: {progress:?}"
        );
    }
    app.press("wish-pool-character-four-star");
    assert!(
        app.frame("wish-pool-character-progress").size.height.0
            <= crate::wishes::PROGRESS_MAX_HEIGHT + 1.0
    );
    app.press("wish-pool-character-five-star");

    app.set_viewport(480.0, 640.0);
    let content = app.frame("launcher-content");
    let narrow_standard = app.frame("wish-pool-standard");
    let narrow_char = app.frame("wish-pool-character");
    let narrow_weapon = app.frame("wish-pool-weapon");
    let narrow_chronicled = app.frame("wish-pool-chronicled");
    for frame in [
        narrow_standard,
        narrow_char,
        narrow_weapon,
        narrow_chronicled,
    ] {
        assert!(frame.size.width.0 <= content.size.width.0 + 1.0);
    }
    assert!(
        narrow_char.origin.y.0 > narrow_standard.origin.y.0
            && narrow_weapon.origin.y.0 > narrow_char.origin.y.0
            && narrow_chronicled.origin.y.0 > narrow_weapon.origin.y.0,
        "expected vertical reflow at 480x640: standard={narrow_standard:?}, character={narrow_char:?}, weapon={narrow_weapon:?}, chronicled={narrow_chronicled:?}"
    );

    app.press("launcher-theme-toggle");
    for test_id in [
        "wish-pool-standard",
        "wish-pool-character",
        "wish-pool-weapon",
        "wish-pool-chronicled",
        "wish-pool-character-progress",
    ] {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "expected {test_id} to render in dark theme: {frame:?}"
        );
    }

    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn wish_detail_table_is_bounded_and_scrolls_horizontally_when_narrow() -> Result<(), String> {
    let wishes: Vec<crate::wishes::archive::Wish> =
        serde_json::from_value(serde_json::Value::Array(
            (1..=60)
                .map(|index| {
                    let rarity = if index % 10 == 0 {
                        "5"
                    } else if index % 3 == 0 {
                        "4"
                    } else {
                        "3"
                    };
                    serde_json::json!({
                        "id": index.to_string(),
                        "time": format!("2025-10-09 08:{:02}:00", index % 60),
                        "item_id": if rarity == "5" { "10000003" } else { "11301" },
                        "name": format!("测试{index}"),
                        "gacha_type": "301",
                        "uigf_gacha_type": "301",
                        "rank_type": rarity,
                        "item_type": "角色",
                    })
                })
                .collect(),
        ))
        .map_err(|error| error.to_string())?;
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        let plan = crate::wishes::store::plan("100000001", &wishes, &[]);
        db.write(|tx| crate::wishes::store::insert(tx, &plan))
    })?;
    app.press("nav-wishes");
    assert!(!app.has("wish-detail-scroll"));
    app.press("wish-detail-toggle");

    let scroll = app.frame("wish-detail-scroll");
    let table = app.frame("wish-detail-table");
    assert!(
        scroll.size.width.0 > 0.0
            && scroll.size.height.0 > 0.0
            && table.size.width.0 >= crate::wishes::DETAIL_TABLE_MIN_WIDTH,
        "expected a bounded detail table: scroll={scroll:?}, table={table:?}"
    );
    assert!(app.frame("wish-detail-row-59").size.width.0 > 0.0);

    app.set_viewport(480.0, 640.0);
    let content = app.frame("launcher-content");
    let narrow_scroll = app.frame("wish-detail-scroll");
    let narrow_table = app.frame("wish-detail-table");
    assert!(
        narrow_scroll.size.width.0 <= content.size.width.0 + 1.0
            && narrow_table.size.width.0 > content.size.width.0,
        "expected the narrow table to overflow into a horizontal scroll: content={content:?}, scroll={narrow_scroll:?}, table={narrow_table:?}"
    );

    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn wish_import_panel_and_dialog_fit_content_across_viewports() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, |db| {
        db.select_uid("123450541", true)?;
        db.select_uid("123450542", true)?;
        Ok(())
    })?;
    app.press("nav-wishes");
    app.press("wish-import-open");

    let content = app.frame("launcher-content");
    let panel_ids = ["wish-import-panel", "wish-import-start"];
    for test_id in panel_ids {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0
                && frame.size.height.0 > 0.0
                && frame.size.width.0 <= content.size.width.0 + 1.0,
            "expected {test_id} inside content: frame={frame:?}, content={content:?}"
        );
    }

    let archive =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/uigf-v4.1-multi.json");
    app.type_text("uigf-file", &archive.to_string_lossy());
    app.press("wish-import-start");

    let dialog_ids = [
        "wish-import-dialog",
        "wish-import-card",
        "wish-import-cancel",
    ];
    for test_id in dialog_ids {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "expected positive dialog bounds for {test_id}: {frame:?}"
        );
    }
    let dialog = app.frame("wish-import-dialog");
    let card = app.frame("wish-import-card");
    assert!(
        card.size.width.0 <= dialog.size.width.0 + 1.0
            && card.origin.x.0 >= dialog.origin.x.0 - 1.0,
        "expected dialog card inside dialog: card={card:?}, dialog={dialog:?}"
    );

    app.set_viewport(520.0, 640.0);
    let narrow_dialog = app.frame("wish-import-dialog");
    let narrow_card = app.frame("wish-import-card");
    assert!(
        narrow_card.size.width.0 <= narrow_dialog.size.width.0 + 1.0
            && narrow_card.origin.x.0 >= narrow_dialog.origin.x.0 - 1.0,
        "expected narrow dialog card inside dialog: card={narrow_card:?}, dialog={narrow_dialog:?}"
    );
    app.press("wish-import-cancel");
    Ok(())
}

fn assert_setting_grid(app: &LayoutHarness, label: &str) {
    let content = app.frame("launcher-content");
    let panel = app.frame("plugin-settings-panel-AlphaTool");
    assert!(
        panel.size.width.0 > 0.0
            && panel.size.height.0 > 0.0
            && panel.size.width.0 <= content.size.width.0 + 1.0,
        "{label}: settings panel overflows: panel={panel:?}, content={content:?}"
    );
    let frames: Vec<Bounds<Points>> = (0..4)
        .map(|index| app.frame(&format!("plugin-setting-AlphaTool-{index}")))
        .collect();
    for (index, frame) in frames.iter().enumerate() {
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "{label}: setting cell {index} has no bounds: {frame:?}"
        );
        assert!(
            frame.origin.x.0 >= panel.origin.x.0 - 1.0
                && frame.origin.x.0 + frame.size.width.0
                    <= panel.origin.x.0 + panel.size.width.0 + 1.0,
            "{label}: setting cell {index} overflows the panel: frame={frame:?}, panel={panel:?}"
        );
    }
    for (index, first) in frames.iter().enumerate() {
        for second in &frames[index + 1..] {
            let apart_x = first.origin.x.0 + first.size.width.0 <= second.origin.x.0 + 1.0
                || second.origin.x.0 + second.size.width.0 <= first.origin.x.0 + 1.0;
            let apart_y = first.origin.y.0 + first.size.height.0 <= second.origin.y.0 + 1.0
                || second.origin.y.0 + second.size.height.0 <= first.origin.y.0 + 1.0;
            assert!(
                apart_x || apart_y,
                "{label}: setting cells overlap: first={first:?}, second={second:?}"
            );
        }
    }
    if panel.size.width.0 >= 2.0 * 320.0 + 8.0 + 20.0 {
        assert!(
            (frames[0].origin.y.0 - frames[1].origin.y.0).abs() < 1.0,
            "{label}: expected a wide settings grid to place the first two settings side by side: {:?} / {:?}",
            frames[0],
            frames[1]
        );
    }
}

fn assert_plugin_controls_match_design(app: &LayoutHarness, label: &str) {
    let get = app.frame("plugins-get");
    let folder = app.frame("plugins-open-folder");
    assert!(
        get.origin.x.0 < folder.origin.x.0
            && (get.origin.y.0 - folder.origin.y.0).abs() < 1.0
            && (get.size.height.0 - 36.0).abs() < 1.0
            && (folder.size.height.0 - 36.0).abs() < 1.0,
        "{label}: expected the primary 获取插件 button before 打开文件夹: get={get:?}, folder={folder:?}"
    );

    let settings = app.frame("plugin-settings-toggle-AlphaTool");
    let delete = app.frame("plugin-delete-AlphaTool");
    assert!(
        settings.origin.x.0 < delete.origin.x.0
            && (settings.origin.y.0 - delete.origin.y.0).abs() < 1.0
            && (settings.size.height.0 - 32.0).abs() < 1.0
            && (delete.size.height.0 - 32.0).abs() < 1.0,
        "{label}: expected 插件设置 before 删除 at 32px: settings={settings:?}, delete={delete:?}"
    );

    let cell = app.frame("plugin-setting-AlphaTool-0");
    let numeric = app.frame("plugin-setting-input-AlphaTool-0");
    let boolean = app.frame("plugin-setting-switch-AlphaTool-1");
    let enum_field = app.frame("plugin-setting-select-AlphaTool-3");
    assert!(
        (cell.size.height.0 - 36.0).abs() < 1.0,
        "{label}: expected 36px setting rows: cell={cell:?}"
    );
    assert!(
        (numeric.size.width.0 - 68.0).abs() < 1.0 && (numeric.size.height.0 - 26.0).abs() < 1.0,
        "{label}: expected a 68x26 numeric field: field={numeric:?}"
    );
    assert!(
        (boolean.size.width.0 - 36.0).abs() < 1.0 && (boolean.size.height.0 - 20.0).abs() < 1.0,
        "{label}: expected a 36x20 setting switch: switch={boolean:?}"
    );
    assert!(
        (enum_field.size.width.0 - 120.0).abs() < 1.0
            && (enum_field.size.height.0 - 28.0).abs() < 1.0,
        "{label}: expected a 120x28 enum field: field={enum_field:?}"
    );
}

fn assert_three_setting_columns(app: &LayoutHarness, label: &str) {
    let frames: Vec<Bounds<Points>> = (0..4)
        .map(|index| app.frame(&format!("plugin-setting-AlphaTool-{index}")))
        .collect();
    assert!(
        (frames[0].origin.y.0 - frames[1].origin.y.0).abs() < 1.0
            && (frames[1].origin.y.0 - frames[2].origin.y.0).abs() < 1.0,
        "{label}: expected the first three settings on one row: {:?} / {:?} / {:?}",
        frames[0],
        frames[1],
        frames[2]
    );
    assert!(
        frames[3].origin.y.0 >= frames[0].origin.y.0 + frames[0].size.height.0 - 1.0,
        "{label}: expected the fourth setting on the next row: {:?} / {:?}",
        frames[0],
        frames[3]
    );
}

fn assert_plugin_nodes_fit_content(app: &LayoutHarness, ids: &[&str]) {
    let content = app.frame("launcher-content");
    for test_id in ids {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "expected positive bounds for {test_id}: {frame:?}"
        );
        assert!(
            frame.origin.x.0 >= -1.0 && frame.size.width.0 <= content.size.width.0 + 1.0,
            "{test_id} overflows content bounds: frame={frame:?}, content={content:?}"
        );
    }
}

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Result<Self, String> {
        static LAYOUT_TEST_COUNTER: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let seq = LAYOUT_TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "genshin-go-{prefix}-{}-{}-{seq}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        Ok(Self(root))
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn seed_layout_plugins(plugins_dir: &Path) -> Result<(), String> {
    let alpha = plugins_dir.join("AlphaTool");
    let zed = plugins_dir.join("ZedPlugin");
    std::fs::create_dir_all(&alpha).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&zed).map_err(|e| e.to_string())?;
    std::fs::write(
        alpha.join("config.ini"),
        concat!(
            "[General]\r\n",
            "Version=2.0\r\n",
            "[Fps]\r\n",
            "Name=帧率上限\r\n",
            "Type=int\r\n",
            "Value=60\r\n",
            "[Boost]\r\n",
            "Name=性能模式\r\n",
            "Type=bool\r\n",
            "Value=1\r\n",
            "[Rate]\r\n",
            "Name=渲染倍率\r\n",
            "Type=float\r\n",
            "Value=1.5\r\n",
            "[Mode]\r\n",
            "Name=运行模式\r\n",
            "Type=enum\r\n",
            "Options=[{\"Value\":\"fast\",\"Label\":\"极速\"},{\"Value\":\"stable\",\"Label\":\"稳定\"}]\r\n",
            "Value=fast\r\n",
        ),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(alpha.join("alpha.dll"), b"a").map_err(|e| e.to_string())?;
    std::fs::write(
        zed.join("Config.ini"),
        "[general]\r\nName=主界面UI自定义\r\nVersion=v1.2.0\r\nDeveloper=风间千雪\r\nDescription=隐藏界面元素\r\nFile=entry.dll\r\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(zed.join("entry.dll"), b"z").map_err(|e| e.to_string())
}

fn seed_injection_enabled(db: &LocalDb) -> Result<(), String> {
    std::fs::write(
        db.app_data().legacy_plugin_state_path(),
        r#"{"version":1,"injection_enabled":true,"plugins":{}}"#,
    )
    .map_err(|error| error.to_string())
}

fn seed_detail_roster(db: &LocalDb) -> Result<(), String> {
    crate::roster::save_captured(
        db,
        "123450781",
        &[crate::roster::Character {
            guid: Some("guid-anemo".into()),
            config_id: Some("10000005".into()),
            key: "Traveler".into(),
            element: Some("Anemo".into()),
            level: 80,
            ascension: 5,
            constellation: 4,
            talent: crate::roster::Talent {
                auto: 6,
                skill: 7,
                burst: 8,
            },
        }],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    Ok(())
}

fn seed_sign_in_account(db: &LocalDb) -> Result<VerifiedAccount, String> {
    let profile = db.save_authorization(
        Authorization {
            account_id: "200000001".into(),
            cookie_header: "account_id_v2=fixture; ltoken=fixture".into(),
            community_cookie: Some("ltoken_v2=fixture".into()),
        },
        "100000001",
        None,
    )?;
    profile
        .account
        .ok_or_else(|| "missing seeded account".to_owned())
}

fn seed_game_sign_in_record(db: &LocalDb, account: &VerifiedAccount) -> Result<(), String> {
    db.save_game_sign_in_record(
        account,
        &GameSignInRecord {
            day: SAMPLE_DAY,
            status: GameSignInStatus::AlreadySigned,
            reward_name: Some("原石".into()),
            reward_count: Some(20),
            month_signed_days: Some(12),
            updated_at: SAMPLE_WALL,
        },
    )
}

/// Seeds the filled contract state: one active UID with a verified account,
/// roster, inventory, imported wishes, and completed achievements.
fn seed_filled_workbench(db: &LocalDb) -> Result<VerifiedAccount, String> {
    const UID: &str = "123450541";

    let profile = db.save_authorization(
        Authorization {
            account_id: "200000001".into(),
            cookie_header: "account_id_v2=fixture; ltoken=fixture".into(),
            community_cookie: Some("ltoken_v2=fixture".into()),
        },
        UID,
        None,
    )?;
    let account = profile
        .account
        .ok_or_else(|| "missing seeded account".to_owned())?;
    seed_game_sign_in_record(db, &account)?;

    crate::roster::save_captured(
        db,
        UID,
        &[preset_character("guid-anemo", "Anemo")],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    let inventory = crate::inventory::archive::Inventory {
        weapons: vec![crate::inventory::archive::Weapon {
            key: "DullBlade".into(),
            level: 20,
            ascension: 1,
            refinement: 1,
            location: None,
            lock: Some(false),
            extra: std::collections::BTreeMap::default(),
        }],
        artifacts: vec![preset_artifact(
            "GladiatorsFinale",
            "flower",
            20,
            "hp",
            Some("Traveler"),
            &[],
        )],
        materials: std::collections::BTreeMap::default(),
    };
    crate::inventory::save_captured_inventory(db, UID, &inventory, 1_760_000_000_000)?;
    crate::achievements::store::save_captured_completions(db, UID, &[80_001, 83_009])?;

    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/uigf-v4.0-initial.json");
    let archive = crate::wishes::archive::Archive::read(&fixture)?;
    let group = archive
        .groups
        .first()
        .ok_or_else(|| "wish fixture has no group".to_owned())?;
    let plan = crate::wishes::store::preview(db, UID, group)?;
    crate::wishes::store::import(db, group, &plan)?;

    db.select_uid(UID, false)?;
    Ok(account)
}

fn assert_within_width(inner: Bounds<Points>, outer: Bounds<Points>, label: &str) {
    assert!(
        inner.size.width.0 > 0.0 && inner.size.width.0 <= outer.size.width.0 + 1.0,
        "{label}: {inner:?} is wider than {outer:?}"
    );
}

fn assert_horizontally_inside(inner: Bounds<Points>, outer: Bounds<Points>, label: &str) {
    assert!(
        inner.size.width.0 > 0.0
            && inner.size.height.0 > 0.0
            && inner.origin.x.0 >= outer.origin.x.0 - 1.0
            && inner.origin.x.0 + inner.size.width.0 <= outer.origin.x.0 + outer.size.width.0 + 1.0,
        "{label}: {inner:?} is horizontally outside {outer:?}"
    );
}

fn assert_inside(inner: Bounds<Points>, outer: Bounds<Points>, label: &str) {
    assert!(
        inner.size.width.0 > 0.0
            && inner.size.height.0 > 0.0
            && inner.origin.x.0 >= outer.origin.x.0 - 1.0
            && inner.origin.y.0 >= outer.origin.y.0 - 1.0
            && inner.origin.x.0 + inner.size.width.0 <= outer.origin.x.0 + outer.size.width.0 + 1.0
            && inner.origin.y.0 + inner.size.height.0
                <= outer.origin.y.0 + outer.size.height.0 + 1.0,
        "{label}: {inner:?} is outside {outer:?}"
    );
}

fn assert_sidebar_geometry(app: &LayoutHarness, label: &str, width: f32) {
    let sidebar = app.absolute_frame("launcher-sidebar");
    let content = app.absolute_frame("launcher-content");
    let settings = app.absolute_frame("launcher-sidebar-bottom");
    assert!(
        (sidebar.size.width.0 - width).abs() < 0.5,
        "{label}: sidebar width {sidebar:?} is not {width}"
    );
    assert!(
        sidebar.origin.x.0 + sidebar.size.width.0 <= content.origin.x.0 + 0.5,
        "{label}: sidebar overlaps content: sidebar={sidebar:?}, content={content:?}"
    );
    assert_inside(settings, sidebar, &format!("{label} settings"));
    assert!(
        settings.origin.y.0 >= sidebar.origin.y.0,
        "{label}: settings must stay inside the sidebar column"
    );

    let mut previous_bottom = sidebar.origin.y.0;
    for test_id in SIDEBAR_NAV_IDS {
        let nav = app.absolute_frame(test_id);
        assert_inside(nav, sidebar, &format!("{label} {test_id}"));
        assert!(
            nav.origin.y.0 + 0.5 >= previous_bottom,
            "{label}: {test_id} overlaps the previous navigation entry: {nav:?}"
        );
        assert!(
            nav.origin.y.0 + nav.size.height.0 <= settings.origin.y.0 + 1.0,
            "{label}: {test_id} overlaps the fixed settings entry: nav={nav:?}, settings={settings:?}"
        );
        previous_bottom = nav.origin.y.0 + nav.size.height.0;
    }
}

fn assert_encyclopedia_grid(app: &LayoutHarness, columns: usize, label: &str) {
    let cards = app.absolute_frames_with_prefix("encyclopedia-card-");
    assert!(
        cards.len() >= 8,
        "{label}: expected a full first page, found {} cards",
        cards.len()
    );
    let list = app.absolute_frame("encyclopedia-list");
    for (test_id, frame) in &cards {
        assert_inside(*frame, list, &format!("{label} {test_id}"));
    }
    for chunk in cards[..8].chunks(columns) {
        let top = chunk[0].1.origin.y.0;
        assert!(
            chunk
                .iter()
                .all(|(_, frame)| (frame.origin.y.0 - top).abs() < 1.0),
            "{label}: expected {columns} cards per row: {chunk:?}"
        );
        assert!(
            chunk
                .windows(2)
                .all(|pair| pair[0].1.origin.x.0 < pair[1].1.origin.x.0),
            "{label}: cards must remain ordered left to right: {chunk:?}"
        );
    }
    assert!(
        cards[columns].1.origin.y.0 > cards[0].1.origin.y.0,
        "{label}: expected the grid to wrap after {columns} columns: {:?}",
        &cards[..=columns]
    );
}

fn assert_encyclopedia_search_row(app: &mut LayoutHarness, label: &str) {
    let content = app.absolute_frame("launcher-content");
    let row = app.absolute_frame("encyclopedia-search-row");
    let input = app.absolute_frame("encyclopedia-search");
    assert_inside(row, content, &format!("{label} search row"));
    assert_inside(input, row, &format!("{label} search input"));
    app.type_text("encyclopedia-search", "正义");
    assert!(
        app.has("encyclopedia-search-results"),
        "{label}: expected global search results for 正义"
    );
    assert_horizontally_inside(
        app.absolute_frame("encyclopedia-search-results"),
        content,
        &format!("{label} search results"),
    );
    assert_horizontally_inside(
        app.absolute_frame("encyclopedia-search-summary"),
        content,
        &format!("{label} search summary"),
    );
}

fn assert_encyclopedia_detail_columns(app: &mut LayoutHarness, label: &str) -> Result<(), String> {
    let mut targets = app.absolute_frames_with_prefix("encyclopedia-result-");
    if targets.is_empty() {
        targets = app.absolute_frames_with_prefix("encyclopedia-card-");
    }
    let Some((target_id, _)) = targets.first() else {
        return Err(format!("{label}: missing encyclopedia entry"));
    };
    let target_id = target_id.clone();
    app.press(&target_id);
    let content = app.absolute_frame("launcher-content");
    let columns = app.absolute_frame("encyclopedia-detail-columns");
    let left = app.absolute_frame("encyclopedia-detail-left");
    let right = app.absolute_frame("encyclopedia-detail-right");
    assert_horizontally_inside(columns, content, &format!("{label} detail columns"));
    assert_inside(left, columns, &format!("{label} detail left column"));
    assert_inside(right, columns, &format!("{label} detail right column"));
    assert!(
        (left.origin.y.0 - right.origin.y.0).abs() < 1.0,
        "{label}: detail columns must share a row: left={left:?}, right={right:?}"
    );
    assert!(
        left.origin.x.0 + left.size.width.0 <= right.origin.x.0 + 1.0,
        "{label}: detail columns overlap: left={left:?}, right={right:?}"
    );
    Ok(())
}

fn assert_same_tab_geometry(
    first: &[(Bounds<Points>, Bounds<Points>)],
    second: &[(Bounds<Points>, Bounds<Points>)],
    label: &str,
    compare_origin: bool,
) {
    assert_eq!(first.len(), second.len(), "{label}: tab count changed");
    for (index, ((first_tab, first_mark), (second_tab, second_mark))) in
        first.iter().zip(second).enumerate()
    {
        let same_size = |a: &Bounds<Points>, b: &Bounds<Points>| {
            (a.size.width.0 - b.size.width.0).abs() < 0.5
                && (a.size.height.0 - b.size.height.0).abs() < 0.5
        };
        let same_origin = |a: &Bounds<Points>, b: &Bounds<Points>| {
            (a.origin.x.0 - b.origin.x.0).abs() < 0.5 && (a.origin.y.0 - b.origin.y.0).abs() < 0.5
        };
        assert!(
            same_size(first_tab, second_tab)
                && same_size(first_mark, second_mark)
                && (!compare_origin
                    || (same_origin(first_tab, second_tab)
                        && same_origin(first_mark, second_mark))),
            "{label}: tab {index} geometry changed: first={first_tab:?}/{first_mark:?}, second={second_tab:?}/{second_mark:?}"
        );
    }
}

fn assert_settings_tabs(app: &LayoutHarness, label: &str) -> Vec<(Bounds<Points>, Bounds<Points>)> {
    let content = app.absolute_frame("launcher-content");
    let tabs = app.absolute_frame("settings-tabs");
    assert_inside(tabs, content, &format!("{label} tabs"));
    let mut frames = Vec::new();
    let mut previous_right = tabs.origin.x.0;
    for (tab_id, indicator_id) in SETTINGS_TAB_IDS {
        let tab = app.absolute_frame(tab_id);
        let indicator = app.absolute_frame(indicator_id);
        assert_inside(tab, tabs, &format!("{label} {tab_id}"));
        assert_inside(indicator, tab, &format!("{label} {indicator_id}"));
        assert!(
            tab.origin.x.0 + 0.5 >= previous_right,
            "{label}: {tab_id} overlaps the previous tab: {tab:?}"
        );
        assert!(
            (indicator.origin.x.0 - tab.origin.x.0).abs() < 0.5
                && (indicator.size.width.0 - tab.size.width.0).abs() < 0.5
                && (indicator.origin.y.0 + indicator.size.height.0
                    - (tab.origin.y.0 + tab.size.height.0))
                    .abs()
                    < 0.5,
            "{label}: {indicator_id} must span the bottom edge of {tab_id}: indicator={indicator:?}, tab={tab:?}"
        );
        previous_right = tab.origin.x.0 + tab.size.width.0;
        frames.push((tab, indicator));
    }
    assert!(
        frames
            .iter()
            .all(|(frame, _)| (frame.origin.y.0 - frames[0].0.origin.y.0).abs() < 0.5),
        "{label}: every underline tab must share one row: {frames:?}"
    );
    frames
}

fn assert_rows_fit(app: &LayoutHarness, parent_id: &str, row_ids: &[&str], label: &str) {
    let parent = app.frame(parent_id);
    for row_id in row_ids {
        assert!(app.has(row_id), "{label}: missing stage row {row_id}");
        assert_within_width(app.frame(row_id), parent, &format!("{label} {row_id}"));
    }
}

fn assert_wish_grid(
    app: &LayoutHarness,
    cards: &[&str],
    columns: usize,
    label: &str,
) -> Vec<Bounds<Points>> {
    let frames: Vec<_> = cards.iter().map(|id| app.frame(id)).collect();
    for chunk in frames.chunks(columns) {
        let top = chunk[0].origin.y.0;
        assert!(
            chunk
                .iter()
                .all(|frame| (frame.origin.y.0 - top).abs() < 1.0),
            "{label}: expected {columns} cards per row: {frames:?}"
        );
        assert!(
            chunk
                .windows(2)
                .all(|pair| pair[0].origin.x.0 < pair[1].origin.x.0),
            "{label}: cards must stay ordered left to right: {frames:?}"
        );
    }
    if frames.len() > columns {
        assert!(
            frames[columns].origin.y.0 > frames[0].origin.y.0,
            "{label}: expected cards to wrap after {columns} columns: {frames:?}"
        );
    }
    assert!(
        frames.iter().all(|frame| frame.size.width.0 > 0.0),
        "{label}: every pool card needs a positive width: {frames:?}"
    );
    frames
}

#[test]
fn plugins_page_layout_works_across_states_sidebars_and_themes() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, |db| {
        seed_layout_plugins(&db.app_data().plugins_root())
    })?;
    app.press("nav-plugins");

    // OFF state hides management area.
    assert!(!app.has("plugins-management-area"));
    assert_plugin_nodes_fit_content(&app, &["plugins-risk-card", "plugins-injection-switch"]);

    // Confirm modal opens with positive bounds.
    app.press("plugins-injection-switch");
    let dialog_card = app.frame("plugins-confirm-card");
    let cancel_btn = app.frame("plugins-confirm-cancel");
    let accept_btn = app.frame("plugins-confirm-accept");
    assert!(
        dialog_card.size.width.0 > 0.0
            && dialog_card.size.height.0 > 0.0
            && cancel_btn.size.width.0 > 0.0
            && accept_btn.size.width.0 > 0.0,
        "expected positive dialog bounds: card={dialog_card:?}, cancel={cancel_btn:?}, accept={accept_btn:?}"
    );

    // Confirming enables management area and plugin cards across sidebar/viewport/theme changes.
    app.press("plugins-confirm-accept");
    app.press("plugin-settings-toggle-AlphaTool");
    let on_ids = [
        "plugins-risk-card",
        "plugins-injection-switch",
        "plugins-management-area",
        "plugins-toolbar",
        "plugins-open-folder",
        "plugins-get",
        "plugin-card-AlphaTool",
        "plugin-delete-AlphaTool",
        "plugin-settings-toggle-AlphaTool",
        "plugin-settings-panel-AlphaTool",
        "plugin-toggle-AlphaTool",
        "plugin-card-ZedPlugin",
        "plugin-delete-ZedPlugin",
        "plugin-toggle-ZedPlugin",
    ];
    let assert_non_overlapping = |app: &LayoutHarness, label: &str| {
        assert_plugin_nodes_fit_content(app, &on_ids);
        assert_setting_grid(app, label);
        let alpha_card = app.frame("plugin-card-AlphaTool");
        let zed_card = app.frame("plugin-card-ZedPlugin");
        assert!(
            zed_card.origin.y.0 >= alpha_card.origin.y.0 + alpha_card.size.height.0 - 1.0,
            "{label}: plugin cards overlapped: alpha={alpha_card:?}, zed={zed_card:?}"
        );
    };
    assert_non_overlapping(&app, "expanded 1040x720");
    assert_plugin_controls_match_design(&app, "expanded 1040x720");

    app.set_viewport(1320.0, 870.0);
    assert_non_overlapping(&app, "expanded 1320x870");
    assert_three_setting_columns(&app, "expanded 1320x870");
    app.set_viewport(1040.0, 720.0);

    app.press("launcher-sidebar-toggle");
    assert_non_overlapping(&app, "collapsed 1040x720");

    app.set_viewport(520.0, 640.0);
    assert_non_overlapping(&app, "narrow 520x640");

    app.press("plugin-setting-select-AlphaTool-3");
    let options = app.frame("plugin-setting-option-AlphaTool-3-1");
    let content = app.frame("launcher-content");
    assert!(
        options.size.width.0 > 0.0
            && options.origin.x.0 >= -1.0
            && options.size.width.0 <= content.size.width.0 + 1.0,
        "narrow 520x640: enum options overflow: options={options:?}, content={content:?}"
    );
    app.press("plugin-setting-option-AlphaTool-3-1");
    assert_non_overlapping(&app, "narrow 520x640 enum selected");

    app.press("launcher-theme-toggle");
    assert_non_overlapping(&app, "dark theme 520x640");

    Ok(())
}

#[test]
fn plugin_delete_confirmation_and_get_dialog_scroll_at_760x600() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared(760.0, 600.0, Vec::new(), None, |db| {
        seed_layout_plugins(&db.app_data().plugins_root())
    })?;
    app.press("nav-plugins");
    app.press("plugins-injection-switch");
    app.press("plugins-confirm-accept");

    app.press("plugin-delete-AlphaTool");
    assert!(
        app.text("plugins-delete-body").contains("AlphaTool"),
        "删除插件确认必须写明目标插件名称"
    );
    app.press("plugins-delete-cancel");
    assert!(app.has("plugin-card-AlphaTool"));

    app.press("plugins-get");
    let dialog = app.absolute_frame("plugins-get-card");
    assert!(
        dialog.origin.y.0 >= -1.0
            && dialog.origin.y.0 + dialog.size.height.0 <= 601.0
            && dialog.size.height.0 <= 600.0,
        "760x600 下获取插件弹窗不应垂直溢出：{dialog:?}"
    );
    assert!(app.has("plugins-get-scroll"));
    app.press("plugins-get-close");

    app.press("plugin-delete-AlphaTool");
    app.press("plugins-delete-confirm");
    assert!(!app.has("plugin-card-AlphaTool"));
    Ok(())
}

#[test]
fn game_proxy_status_matches_home_character_detail_and_plugin_entry() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared_proxy(
        1100.0,
        900.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "disconnected",
        |db| {
            seed_injection_enabled(db)?;
            seed_detail_roster(db)
        },
    )?;
    let states = [
        ("injection-disabled", "注入未开启"),
        ("game-not-running", "游戏未运行"),
        ("disconnected", "未连接"),
        ("connected", "已连接"),
        ("version-mismatch", "版本不匹配"),
    ];
    for (key, label) in states {
        app.set_proxy_status(key);
        assert_eq!(app.text("home-preset-proxy-status"), label);
        assert_eq!(app.text("home-preset-badge-text"), label);
    }

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    for (key, label) in states {
        app.set_proxy_status(key);
        assert_eq!(
            app.text("profile-character-detail-proxy-status"),
            format!("状态：{label}")
        );
        if key == "connected" {
            assert!(!app.has("profile-character-detail-readonly"));
            assert!(app.has("profile-character-detail-preset-create"));
            assert!(!app.has("profile-character-detail-preset-create-disabled"));
        } else {
            assert!(
                app.text("profile-character-detail-readonly")
                    .contains("只读模式")
            );
            assert!(!app.has("profile-character-detail-preset-create"));
            assert!(
                app.text("profile-character-detail-preset-create-disabled")
                    .contains("只读")
            );
        }
    }

    app.press("nav-plugins");
    for (key, label) in states {
        app.set_proxy_status(key);
        assert_eq!(
            app.text("plugins-builtin-agent-proxy-status"),
            format!("代理状态：{label}")
        );
    }
    Ok(())
}

#[test]
fn builtin_agent_entry_shows_disabled_guidance_and_keeps_state_after_restart() -> Result<(), String>
{
    let mut app = LayoutHarness::open_prepared_proxy(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| seed_layout_plugins(&db.app_data().plugins_root()),
    )?;

    assert_eq!(app.text("home-preset-proxy-status"), "注入未开启");
    assert!(app.has("home-preset-open-plugins"));
    assert!(app.text("home-preset-readonly").contains("只读模式"));

    app.press("nav-plugins");
    assert!(app.has("plugins-builtin-agent"));
    assert!(app.text("plugins-builtin-agent-enabled").contains("未启用"));
    assert!(app.text("plugins-builtin-agent-guide").contains("启用注入"));
    assert!(app.has("plugin-toggle-GenshinGoAgent"));
    assert!(!app.has("plugin-delete-GenshinGoAgent"));
    assert!(
        app.text("plugins-builtin-agent-version")
            .contains(crate::game_proxy::AGENT_VERSION)
    );
    assert_eq!(app.text("plugins-builtin-agent-update"), "随启动器更新");

    app.press("plugins-injection-switch");
    app.press("plugins-confirm-accept");
    assert_eq!(app.text("plugins-builtin-agent-enabled"), "已启用");
    assert_eq!(
        app.text("plugins-builtin-agent-proxy-status"),
        "代理状态：已连接"
    );
    assert!(!app.has("plugins-builtin-agent-guide"));

    app.press("plugin-toggle-GenshinGoAgent");
    assert!(
        app.text("plugins-builtin-agent-enabled")
            .contains("未启用 · 代理已停用")
    );
    assert_eq!(
        app.text("plugins-builtin-agent-proxy-status"),
        "代理状态：代理已停用"
    );
    assert!(app.text("plugins-builtin-agent-guide").contains("重新开启"));
    assert!(app.has("plugin-card-AlphaTool"));
    let version = app.text("plugins-builtin-agent-version");

    let mut reopened = app.reopen(1040.0, 720.0)?;
    reopened.press("nav-plugins");
    assert_eq!(reopened.text("plugins-builtin-agent-version"), version);
    assert!(
        reopened
            .text("plugins-builtin-agent-enabled")
            .contains("未启用 · 代理已停用")
    );
    assert!(reopened.has("plugins-management-area"));
    assert!(reopened.has("plugin-card-AlphaTool"));
    reopened.press("nav-home");
    assert_eq!(reopened.text("home-preset-proxy-status"), "代理已停用");
    assert!(reopened.has("home-preset-open-plugins"));
    Ok(())
}

#[test]
fn home_launch_button_shows_injection_state_without_overflow_across_viewports_and_themes()
-> Result<(), String> {
    let mut app = LayoutHarness::open_prepared(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            seed_layout_plugins(&db.app_data().plugins_root())?;
            std::fs::write(
                db.app_data().legacy_plugin_state_path(),
                r#"{"version":1,"injection_enabled":true,"plugins":{}}"#,
            )
            .map_err(|error| error.to_string())
        },
    )?;

    let assert_home_button_fits = |app: &LayoutHarness, label: &str| {
        let copy = app.frame("launcher-home-copy");
        let launch_btn = app.frame("launcher-ordinary-launch");
        let landscape = app.frame("launcher-home-landscape");
        assert!(
            launch_btn.size.width.0 > 0.0 && launch_btn.size.height.0 > 0.0,
            "{label}: expected positive home launch button bounds: {launch_btn:?}"
        );
        assert!(
            launch_btn.origin.x.0 >= copy.origin.x.0 - 1.0
                && launch_btn.origin.x.0 + launch_btn.size.width.0
                    <= copy.origin.x.0 + copy.size.width.0 + 1.0
                && launch_btn.origin.y.0 + launch_btn.size.height.0
                    <= copy.origin.y.0 + copy.size.height.0 + 1.0,
            "{label}: launch button overflows home copy: btn={launch_btn:?}, copy={copy:?}"
        );
        assert!(
            landscape.size.width.0 <= 1.0
                || landscape.origin.x.0 >= copy.origin.x.0 + copy.size.width.0 - 1.0,
            "{label}: copy overlaps landscape: copy={copy:?}, landscape={landscape:?}"
        );
    };

    assert_home_button_fits(&app, "expanded 1040x720");
    app.press("launcher-sidebar-toggle");
    assert_home_button_fits(&app, "collapsed 1040x720");
    app.set_viewport(520.0, 640.0);
    assert_home_button_fits(&app, "collapsed 520x640");
    app.press("launcher-theme-toggle");
    assert_home_button_fits(&app, "dark 520x640");
    app.set_viewport(420.0, 640.0);
    assert_home_button_fits(&app, "tight 420x640");

    app.press("nav-plugins");
    app.press("plugin-toggle-AlphaTool");
    app.press("plugin-toggle-ZedPlugin");
    app.press("nav-home");
    assert_home_button_fits(&app, "fallback normal label 420x640");

    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn wish_overview_keeps_four_two_one_columns_across_breakpoints_and_themes() -> Result<(), String> {
    let wishes: Vec<crate::wishes::archive::Wish> = serde_json::from_str(
        r#"[
            {"id":"1","time":"2025-10-09 08:00:00","item_id":"10000002","name":"神里绫华","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"角色"},
            {"id":"2","time":"2025-10-09 08:01:00","item_id":"11401","name":"西风剑","gacha_type":"302","uigf_gacha_type":"302","rank_type":"4","item_type":"武器"},
            {"id":"3","time":"2025-10-09 08:02:00","item_id":"10000021","name":"安柏","gacha_type":"200","uigf_gacha_type":"200","rank_type":"4","item_type":"角色"},
            {"id":"4","time":"2025-10-09 08:03:00","item_id":"10000003","name":"琴","gacha_type":"500","uigf_gacha_type":"500","rank_type":"5","item_type":"角色"}
        ]"#,
    )
    .map_err(|error| error.to_string())?;
    let mut app = LayoutHarness::open_prepared(1320.0, 870.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        let plan = crate::wishes::store::plan("100000001", &wishes, &[]);
        db.write(|tx| crate::wishes::store::insert(tx, &plan))
    })?;
    app.press("nav-wishes");

    let cards = [
        "wish-pool-standard",
        "wish-pool-character",
        "wish-pool-weapon",
        "wish-pool-chronicled",
    ];
    let frames = assert_wish_grid(&app, &cards, 4, "wide 1320x870");
    let min_width = frames
        .iter()
        .map(|frame| frame.size.width.0)
        .fold(f32::INFINITY, f32::min);
    let max_width = frames
        .iter()
        .map(|frame| frame.size.width.0)
        .fold(0.0, f32::max);
    assert!(
        max_width - min_width < 3.0 && min_width > 240.0,
        "wide cards must share one aligned width: min={min_width}, max={max_width}"
    );
    let content = app.frame("launcher-content");
    assert_within_width(frames[3], content, "wide wish card");

    app.set_viewport(900.0, 720.0);
    assert_wish_grid(&app, &cards, 2, "mid 900x720");

    app.set_viewport(760.0, 600.0);
    let compact = assert_wish_grid(&app, &cards, 1, "compact 760x600");
    let content = app.frame("launcher-content");
    assert_within_width(compact[0], content, "compact wish card");

    app.set_viewport(520.0, 640.0);
    let narrow = assert_wish_grid(&app, &cards, 1, "narrow 520x640");
    let content = app.frame("launcher-content");
    assert_within_width(narrow[0], content, "narrow wish card");

    app.press("launcher-theme-toggle");
    let dark_content = app.frame("launcher-content");
    let dark_cards = assert_wish_grid(&app, &cards, 1, "dark narrow 520x640");
    assert_within_width(dark_cards[0], dark_content, "dark narrow wish card");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn achievement_layout_keeps_columns_and_collapses_to_selector_on_narrow() -> Result<(), String> {
    let uid = "100000001";
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[uid.to_owned()])?;
    app.press("nav-achievements");
    app.type_text("achievement-search", "寒冬的冒险家·其二");

    let content = app.frame("launcher-content");
    let sidebar = app.frame("achievement-collection-sidebar");
    let overview = app.frame("achievement-overview");
    assert!(!app.has("achievement-collection-switch"));
    assert_within_width(sidebar, content, "wide collection sidebar");
    assert_within_width(overview, content, "wide achievement overview");
    assert!(
        sidebar.size.width.0 + overview.size.width.0 + 12.0 <= content.size.width.0 + 1.0,
        "wide columns must fit side by side: sidebar={sidebar:?}, overview={overview:?}, content={content:?}"
    );

    let group_id = "achievement-group-86102";
    let row_ids = [
        "achievement-row-86102",
        "achievement-row-86103",
        "achievement-row-86104",
    ];
    let list = app.frame("achievement-list-card");
    assert!(app.has(group_id), "missing stage group {group_id}");
    let wide_group = app.frame(group_id);
    assert_within_width(wide_group, list, group_id);
    assert_within_width(
        app.frame("achievement-group-toggle-86102"),
        wide_group,
        "wide stage toggle",
    );
    assert_rows_fit(&app, group_id, &row_ids, "wide");

    app.set_viewport(900.0, 900.0);
    let content = app.frame("launcher-content");
    let sidebar = app.frame("achievement-collection-sidebar");
    let overview = app.frame("achievement-overview");
    assert!(!app.has("achievement-collection-switch"));
    assert_within_width(sidebar, content, "mid collection sidebar");
    assert_within_width(overview, content, "mid achievement overview");
    assert!(
        sidebar.size.width.0 + overview.size.width.0 + 12.0 <= content.size.width.0 + 1.0,
        "mid columns must fit side by side: sidebar={sidebar:?}, overview={overview:?}, content={content:?}"
    );
    assert_rows_fit(&app, group_id, &row_ids, "mid");

    app.set_viewport(760.0, 900.0);
    let content = app.frame("launcher-content");
    assert!(app.has("achievement-collection-switch"));
    assert!(!app.has("achievement-collection-sidebar"));
    let switch = app.frame("achievement-collection-switch");
    let overview = app.frame("achievement-overview");
    assert_within_width(switch, content, "narrow collection switch");
    assert_within_width(overview, content, "narrow achievement overview");
    let list = app.frame("achievement-list-card");
    assert_within_width(list, content, "narrow achievement list");
    let narrow_group = app.frame(group_id);
    assert_within_width(narrow_group, list, "narrow stage group");
    assert_within_width(
        app.frame("achievement-group-toggle-86102"),
        narrow_group,
        "narrow stage toggle",
    );
    assert_rows_fit(&app, group_id, &row_ids, "narrow");

    app.press("launcher-theme-toggle");
    let dark_content = app.frame("launcher-content");
    let dark_overview = app.frame("achievement-overview");
    assert_within_width(
        dark_overview,
        dark_content,
        "dark narrow achievement overview",
    );
    assert_rows_fit(&app, group_id, &row_ids, "dark narrow");
    Ok(())
}

#[test]
fn game_management_renders_playtime_history_and_the_running_row() -> Result<(), String> {
    let mut app =
        LayoutHarness::open_prepared_running(1040.0, 720.0, Vec::new(), None, true, false, |db| {
            let start = SAMPLE_WALL - 3_600;
            let id = db.playtime_begin(start, start)?;
            db.playtime_finish(id, start + 900, 900, start + 900)
        })?;
    app.press("nav-game");

    assert!(app.has("playtime-section"));
    assert!(app.has("playtime-badge"));
    assert!(app.text("playtime-badge-text").starts_with("游戏中"));
    assert_eq!(app.text("playtime-metric-count-value"), "2 次");
    assert_eq!(app.text("playtime-metric-total-value"), "15 分钟");
    assert!(app.has("playtime-details-toggle"));
    assert!(!app.has("playtime-days"));
    assert!(!app.has("playtime-sessions"));
    app.press("playtime-details-toggle");
    assert_eq!(app.text("playtime-day-0-duration"), "15 分钟");
    assert!(app.has("playtime-session-0"));
    assert!(app.has("playtime-session-1"));
    assert!(
        app.text("playtime-session-0-end").contains("进行中"),
        "running session must stay first in the detail table"
    );
    assert!(!app.has("playtime-empty"));

    app.set_viewport(520.0, 900.0);
    let content = app.frame("launcher-content");
    let section = app.frame("playtime-section");
    assert!(
        section.size.width.0 <= content.size.width.0 + 1.0,
        "playtime card must fit the narrow content: section={section:?}, content={content:?}"
    );
    let days = app.frame("playtime-days");
    let sessions = app.frame("playtime-sessions");
    assert!(
        sessions.origin.y.0 > days.origin.y.0,
        "narrow layout must stack the two playtime columns: days={days:?}, sessions={sessions:?}"
    );

    app.press("launcher-theme-toggle");
    assert!(app.has("playtime-section"));

    // Check the issue #111 narrow breakpoint with real history and a running row.
    app.set_viewport(760.0, 900.0);
    let content = app.frame("launcher-content");
    for test_id in ["playtime-section", "playtime-days", "playtime-sessions"] {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.width.0 <= content.size.width.0 + 1.0,
            "dark narrow 760x900: {test_id} overflows: frame={frame:?}, content={content:?}"
        );
    }
    let days = app.frame("playtime-days");
    let sessions = app.frame("playtime-sessions");
    assert!(
        sessions.origin.y.0 > days.origin.y.0,
        "narrow 760x900: history panels must stack to keep the session columns readable: days={days:?}, sessions={sessions:?}"
    );
    let scroll = app.frame("playtime-sessions-scroll");
    let table = app.frame("playtime-sessions-table");
    assert!(
        scroll.size.width.0 <= content.size.width.0 + 1.0
            && table.size.width.0 >= crate::playtime::SESSIONS_TABLE_MIN_WIDTH - 1.0
            && table.size.width.0 <= scroll.size.width.0 + 1.0,
        "narrow 760x900: session table must fit its stacked panel without squeezing: content={content:?}, scroll={scroll:?}, table={table:?}"
    );

    app.press("playtime-clear");
    assert!(app.has("playtime-clear-dialog"));
    assert!(app.has("playtime-clear-cancel"));
    app.press("playtime-clear-cancel");
    assert!(!app.has("playtime-clear-dialog"));
    assert!(app.has("playtime-session-0"));
    Ok(())
}

#[test]
fn game_management_renders_the_playtime_empty_state() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-game");

    assert!(app.has("playtime-section"));
    assert!(app.has("playtime-empty"));
    assert!(app.has("playtime-clear"));
    assert_eq!(app.text("playtime-badge-text"), "未运行");
    assert!(!app.has("playtime-metric-total"));
    assert!(!app.has("playtime-metric-total-value"));
    assert!(!app.has("playtime-metric-count"));
    assert!(app.text("playtime-empty-text").contains("不足 10 秒"));
    assert!(!app.has("playtime-session-0"));
    Ok(())
}

fn assert_home_cards_layout(app: &LayoutHarness, label: &str) {
    let content = app.frame("launcher-content");
    let card_ids = [
        "home-signin-card",
        "home-current-space-card",
        "home-install-card",
    ];
    let cards: Vec<_> = card_ids.iter().map(|id| app.frame(id)).collect();
    for (id, frame) in card_ids.iter().zip(&cards) {
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "{label}: {id} has no positive bounds: {frame:?}"
        );
        assert_within_width(*frame, content, &format!("{label} {id}"));
    }
    for (index, first) in cards.iter().enumerate() {
        for second in &cards[index + 1..] {
            let apart_x = first.origin.x.0 + first.size.width.0 <= second.origin.x.0 + 1.0
                || second.origin.x.0 + second.size.width.0 <= first.origin.x.0 + 1.0;
            let apart_y = first.origin.y.0 + first.size.height.0 <= second.origin.y.0 + 1.0
                || second.origin.y.0 + second.size.height.0 <= first.origin.y.0 + 1.0;
            assert!(
                apart_x || apart_y,
                "{label}: home cards overlap: first={first:?}, second={second:?}"
            );
        }
    }
    let preset = app.frame("home-preset-card");
    assert!(
        preset.size.width.0 > 0.0 && preset.size.height.0 > 0.0,
        "{label}: preset card has no positive bounds: {preset:?}"
    );
    assert_within_width(preset, content, &format!("{label} home-preset-card"));
    for (id, card) in card_ids.iter().zip(&cards) {
        assert!(
            card.origin.y.0 + card.size.height.0 <= preset.origin.y.0 + 1.0,
            "{label}: preset card overlaps {id}: card={card:?}, preset={preset:?}"
        );
    }
}

#[test]
fn home_summarizes_daily_sign_in_and_playtime_without_card_overlap() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared(
        1320.0,
        870.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            let account = seed_sign_in_account(db)?;
            seed_game_sign_in_record(db, &account)
        },
    )?;

    assert!(app.has("home-playtime-summary"));
    assert_eq!(app.text("home-playtime-text"), "累计游玩 0 分钟");
    assert_eq!(app.text("home-signin-title"), "米游社每日签到");
    assert!(app.text("home-signin-role-value").contains("UID 100000001"));
    assert!(
        app.text("home-signin-community-value").contains("米游币")
            || app.text("home-signin-community-value").contains("待处理")
    );
    let game_value = app.text("home-signin-game-value");
    assert!(
        game_value.contains("已签到")
            && game_value.contains("原石 × 20")
            && game_value.contains("本月 12 天"),
        "unexpected home game sign-in value: {game_value:?}"
    );

    assert_home_cards_layout(&app, "wide 1320x870");

    app.set_viewport(1040.0, 720.0);
    assert_home_cards_layout(&app, "expanded 1040x720");

    app.press("launcher-sidebar-toggle");
    assert_home_cards_layout(&app, "collapsed 1040x720");

    // 760 px is the narrow breakpoint called out by issue #111; keep it
    // explicit instead of relying only on the tighter 520 px case.
    app.set_viewport(760.0, 900.0);
    assert_home_cards_layout(&app, "narrow 760x900");

    let assert_playtime_fits = |app: &LayoutHarness, label: &str| {
        let content = app.frame("launcher-content");
        for test_id in ["playtime-section", "playtime-badge", "playtime-empty"] {
            assert!(
                app.has(test_id),
                "{label}: missing game management test id {test_id}"
            );
            let frame = app.frame(test_id);
            assert!(
                frame.size.width.0 > 0.0 && frame.size.width.0 <= content.size.width.0 + 1.0,
                "{label}: game management {test_id} overflows: frame={frame:?}, content={content:?}"
            );
        }
    };

    app.press("nav-game");
    assert_playtime_fits(&app, "game management 760x900");

    app.press("nav-home");
    app.set_viewport(520.0, 640.0);
    assert_home_cards_layout(&app, "narrow 520x640");

    app.press("launcher-theme-toggle");
    assert_home_cards_layout(&app, "dark narrow 520x640");

    app.set_viewport(760.0, 900.0);
    assert_home_cards_layout(&app, "dark narrow 760x900");
    app.press("nav-game");
    assert_playtime_fits(&app, "dark game management 760x900");

    app.press("nav-community");
    assert!(app.has("community-sign-in-calendar-toggle"));
    assert!(app.has("game-sign-in-history-toggle"));
    assert!(!app.has("community-sign-in-calendar"));
    assert!(!app.has("game-sign-in-history"));
    app.press("community-sign-in-calendar-toggle");
    app.press("game-sign-in-history-toggle");
    let content = app.frame("launcher-content");
    for test_id in [
        "community-sign-in-today",
        "community-sign-in-status",
        "community-sign-in-history",
        "community-sign-in-calendar",
        "game-sign-in-section",
        "game-sign-in-status",
        "game-sign-in-history",
    ] {
        assert!(app.has(test_id), "missing community test id {test_id}");
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.width.0 <= content.size.width.0 + 1.0,
            "community {test_id} overflows: frame={frame:?}, content={content:?}"
        );
    }
    assert!(app.text("game-sign-in-status").starts_with("今日已签到"));

    Ok(())
}

#[test]
fn home_playtime_summary_tracks_a_running_game() -> Result<(), String> {
    let app = LayoutHarness::open_prepared_running(
        1320.0,
        870.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        true,
        false,
        |db| {
            let account = seed_sign_in_account(db)?;
            seed_game_sign_in_record(db, &account)
        },
    )?;

    assert!(app.has("home-playtime-dot"));
    let summary = app.text("home-playtime-text");
    assert!(
        summary.starts_with("游戏中 · 本次已玩"),
        "unexpected running playtime summary: {summary:?}"
    );
    assert!(
        summary.contains("累计"),
        "unexpected running summary: {summary:?}"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one seeded UID pair proves detail rendering, return state, and preset isolation"
)]
fn character_detail_keeps_roster_tab_and_scopes_presets_to_the_browsed_uid() -> Result<(), String> {
    const UID_A: &str = "123450111";
    const UID_B: &str = "123450222";

    let mut app = LayoutHarness::open_prepared(
        1040.0,
        900.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            let artifact =
                |slot_key: &str, main_stat_key: &str| crate::inventory::archive::Artifact {
                    set_key: "GladiatorsFinale".into(),
                    slot_key: slot_key.into(),
                    rarity: 5,
                    main_stat_key: main_stat_key.into(),
                    level: 20,
                    substats: Vec::new(),
                    unactivated_substats: Vec::new(),
                    location: Some("Traveler".into()),
                    lock: Some(false),
                    extra: std::collections::BTreeMap::default(),
                };
            let inventory = crate::inventory::archive::Inventory {
                weapons: Vec::new(),
                artifacts: vec![
                    artifact("flower", "hp"),
                    artifact("plume", "atk"),
                    artifact("sands", "atk_"),
                    artifact("goblet", "pyro_dmg_"),
                    artifact("circlet", "critDMG_"),
                ],
                materials: std::collections::BTreeMap::default(),
            };
            crate::inventory::save_captured_inventory(db, UID_A, &inventory, 1_760_000_000_000)?;
            let character = |guid: &str, element: &str, constellation, auto, skill, burst| {
                crate::roster::Character {
                    guid: Some(guid.into()),
                    config_id: Some("10000005".into()),
                    key: "Traveler".into(),
                    element: Some(element.into()),
                    level: 80,
                    ascension: 5,
                    constellation,
                    talent: crate::roster::Talent { auto, skill, burst },
                }
            };
            crate::roster::save_captured(
                db,
                UID_A,
                &[character("guid-anemo", "Anemo", 4, 6, 7, 8)],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            crate::roster::save_captured(
                db,
                UID_B,
                &[character("guid-geo", "Geo", 2, 5, 6, 7)],
                1_760_000_000_000,
                1_760_000_000_200,
            )?;
            let binding =
                |slot: crate::presets::Slot, guid: &str| crate::presets::PresetSlotBinding {
                    slot,
                    instance_guid: guid.into(),
                    fingerprint: guid.into(),
                    set_key: "GladiatorsFinale".into(),
                    rarity: 5,
                    level: 20,
                    main_stat_key: "atk_".into(),
                };
            for (uid, guid, name) in [
                (UID_A, "guid-anemo", "A 配装"),
                (UID_B, "guid-geo", "B 配装"),
            ] {
                crate::presets::save_preset(
                    db,
                    &crate::presets::PresetDraft {
                        uid: uid.into(),
                        character_guid: guid.into(),
                        config_id: "10000005".into(),
                        character_name: "空".into(),
                        name: name.into(),
                        slots: vec![
                            binding(crate::presets::Slot::Flower, &format!("{guid}-flower")),
                            binding(crate::presets::Slot::Sands, &format!("{guid}-sands")),
                        ],
                    },
                )?;
            }
            db.select_uid(UID_A, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    assert_eq!(
        app.text("profile-active-uid"),
        format!("当前游戏 UID：{UID_A}")
    );
    assert!(app.has("profile-roster-panel"));
    app.press("profile-tab-growth");
    app.press("profile-tab-roster");
    app.press("roster-character-open-Traveler-Anemo");

    assert!(app.has("profile-character-detail"));
    assert_eq!(app.text("profile-character-detail-name"), "角色详情：空");
    assert_eq!(
        app.text("profile-character-detail-element"),
        "元素：风 · 稀有度：5 星"
    );
    assert_eq!(
        app.text("profile-character-detail-level"),
        "等级 80 · 突破 5"
    );
    assert_eq!(app.text("profile-character-detail-constellation"), "命座 4");
    assert_eq!(app.text("profile-character-detail-talents"), "天赋 6/7/8");
    assert!(
        app.text("profile-character-detail-artifact-time")
            .starts_with("采集时间：")
    );
    assert_eq!(
        app.text("profile-character-detail-artifact-flower"),
        "生之花 · 角斗士的终幕礼 · +20 · 生命值"
    );
    assert_eq!(
        app.text("profile-character-detail-artifact-sands"),
        "时之沙 · 角斗士的终幕礼 · +20 · 攻击力百分比"
    );
    assert_eq!(app.text("profile-character-detail-preset-0-name"), "A 配装");
    let slots = app.text("profile-character-detail-preset-0-slots");
    assert!(slots.contains("生之花：角斗士的终幕礼 +20 攻击力百分比"));
    assert!(slots.contains("时之沙：角斗士的终幕礼 +20 攻击力百分比"));
    assert!(slots.contains("死之羽：空位"));
    assert!(!app.has("profile-character-detail-preset-1-name"));

    app.press("profile-character-detail-back");
    assert_eq!(
        app.text("profile-active-uid"),
        format!("当前游戏 UID：{UID_A}")
    );
    assert!(app.has("profile-roster-panel"));
    assert!(app.has("roster-character-open-Traveler-Anemo"));
    assert!(!app.has("profile-character-detail-name"));

    app.press(&format!("profile-switch-uid-{UID_B}"));
    assert_eq!(
        app.text("profile-active-uid"),
        format!("当前游戏 UID：{UID_B}")
    );
    app.press("roster-character-open-Traveler-Geo");
    assert_eq!(app.text("profile-character-detail-name"), "角色详情：空");
    assert_eq!(
        app.text("profile-character-detail-artifact-empty"),
        "暂无包含圣遗物的背包快照"
    );
    assert!(
        !app.has("profile-character-detail-artifact-flower"),
        "no snapshot should not render five empty slot rows"
    );
    assert_eq!(app.text("profile-character-detail-preset-0-name"), "B 配装");
    assert!(!app.has("profile-character-detail-preset-1-name"));

    app.press("profile-character-detail-back");
    assert_eq!(
        app.text("profile-active-uid"),
        format!("当前游戏 UID：{UID_B}")
    );
    assert!(app.has("profile-roster-panel"));
    Ok(())
}

#[cfg(target_os = "windows")]
fn preset_artifact(
    set_key: &str,
    slot_key: &str,
    level: u8,
    main_stat_key: &str,
    location: Option<&str>,
    substats: &[(&str, f64)],
) -> crate::inventory::archive::Artifact {
    crate::inventory::archive::Artifact {
        set_key: set_key.into(),
        slot_key: slot_key.into(),
        rarity: 5,
        main_stat_key: main_stat_key.into(),
        level,
        substats: substats
            .iter()
            .map(|(key, value)| crate::inventory::archive::Substat {
                key: (*key).into(),
                value: *value,
                initial_value: None,
                rolls: Vec::new(),
                extra: std::collections::BTreeMap::default(),
            })
            .collect(),
        unactivated_substats: Vec::new(),
        location: location.map(str::to_owned),
        lock: Some(false),
        extra: std::collections::BTreeMap::default(),
    }
}

#[cfg(target_os = "windows")]
fn preset_character(guid: &str, element: &str) -> crate::roster::Character {
    crate::roster::Character {
        guid: Some(guid.into()),
        config_id: Some("10000005".into()),
        key: "Traveler".into(),
        element: Some(element.into()),
        level: 80,
        ascension: 5,
        constellation: 4,
        talent: crate::roster::Talent {
            auto: 6,
            skill: 7,
            burst: 8,
        },
    }
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one seeded inventory proves creation, validation, filtering, ordering, persistence, and UID isolation"
)]
fn preset_editor_creates_with_empty_slots_and_keeps_results_after_reopen() -> Result<(), String> {
    const UID_A: &str = "123450311";
    const UID_B: &str = "123450322";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            let inventory = crate::inventory::archive::Inventory {
                weapons: Vec::new(),
                artifacts: vec![
                    preset_artifact(
                        "AlphaSet",
                        "flower",
                        20,
                        "hp",
                        Some("Traveler"),
                        &[("critRate_", 6.6)],
                    ),
                    preset_artifact("BetaSet", "flower", 4, "hp", None, &[("critDMG_", 7.0)]),
                    preset_artifact("AlphaSet", "plume", 20, "atk", Some("Traveler"), &[]),
                    preset_artifact("AlphaSet", "sands", 12, "atk_", Some("Traveler"), &[]),
                    preset_artifact("AlphaSet", "goblet", 16, "pyro_dmg_", Some("Traveler"), &[]),
                    preset_artifact("AlphaSet", "circlet", 8, "critDMG_", Some("Traveler"), &[]),
                ],
                materials: std::collections::BTreeMap::default(),
            };
            crate::inventory::save_captured_inventory(db, UID_A, &inventory, 1_760_000_000_000)?;
            crate::roster::save_captured(
                db,
                UID_A,
                &[preset_character("guid-anemo", "Anemo")],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            crate::roster::save_captured(
                db,
                UID_B,
                &[preset_character("guid-geo", "Geo")],
                1_760_000_000_000,
                1_760_000_000_200,
            )?;
            db.select_uid(UID_A, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert!(app.has("profile-character-detail-preset-create"));
    app.press("profile-character-detail-preset-create");
    assert_eq!(app.text("profile-preset-editor-name"), "");
    app.type_text("profile-preset-editor-name", "开荒配装");

    app.press("profile-preset-editor-save");
    assert!(
        app.text("profile-preset-error")
            .contains("至少需要绑定一件圣遗物")
    );

    app.press("profile-preset-editor-current-flower");
    assert!(
        app.text("profile-preset-editor-slot-flower-selected")
            .contains("未识别的圣遗物 +20 生命值")
    );
    app.press("profile-preset-editor-current-sands");
    assert!(
        app.text("profile-preset-editor-slot-sands-selected")
            .contains("未识别的圣遗物 +12 攻击力百分比")
    );
    app.press("profile-preset-editor-clear-sands");
    assert!(
        app.text("profile-preset-editor-slot-sands-summary")
            .contains("空位（穿戴时保留当前装备）")
    );

    app.press("profile-preset-editor-warehouse-flower");
    assert_eq!(
        app.text("profile-preset-picker-title"),
        "从仓库选择：生之花"
    );
    let first = app.text("profile-preset-picker-artifact-0-summary");
    assert!(first.contains("未识别的圣遗物 · +20 · 主词条：生命值"));
    assert!(first.contains("暴击率 +6.6"));
    app.press("profile-preset-picker-sort");
    assert!(
        app.text("profile-preset-picker-artifact-0-summary")
            .contains("未识别的圣遗物 · +4 · 主词条：生命值")
    );
    app.press("profile-preset-picker-filter-0");
    assert!(
        app.text("profile-preset-picker-artifact-0-summary")
            .contains("未识别的圣遗物 · +20")
    );
    assert!(!app.has("profile-preset-picker-artifact-1-summary"));
    app.press("profile-preset-picker-artifact-0-select");
    assert!(app.has("profile-preset-editor"));
    assert!(!app.has("profile-preset-picker"));
    assert!(
        app.text("profile-preset-editor-slot-flower-selected")
            .contains("未识别的圣遗物 +20 生命值")
    );

    app.press("profile-preset-editor-save");
    assert!(!app.has("profile-preset-editor"));
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "开荒配装"
    );
    let slots = app.text("profile-character-detail-preset-0-slots");
    assert!(slots.contains("生之花：未识别的圣遗物 +20 生命值"));
    assert!(slots.contains("时之沙：空位（穿戴时保留当前装备）"));

    let mut app = app.reopen(1200.0, 1100.0)?;
    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "开荒配装"
    );
    assert!(
        app.text("profile-character-detail-preset-0-slots")
            .contains("生之花：未识别的圣遗物 +20 生命值")
    );

    app.press(&format!("profile-switch-uid-{UID_B}"));
    app.press("roster-character-open-Traveler-Geo");
    assert!(app.has("profile-character-detail-preset-empty"));
    assert!(!app.has("profile-character-detail-preset-0-name"));

    app.press(&format!("profile-switch-uid-{UID_A}"));
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "开荒配装"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one seeded preset proves duplicate-name rejection, missing bindings, replacement, clearing, and delete confirmation"
)]
fn preset_editor_rejects_duplicate_names_and_edits_or_deletes_existing_presets()
-> Result<(), String> {
    const UID: &str = "123450411";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            let inventory = crate::inventory::archive::Inventory {
                weapons: Vec::new(),
                artifacts: vec![
                    preset_artifact("AlphaSet", "flower", 20, "hp", Some("Traveler"), &[]),
                    preset_artifact("AlphaSet", "sands", 20, "atk_", Some("Traveler"), &[]),
                ],
                materials: std::collections::BTreeMap::default(),
            };
            crate::inventory::save_captured_inventory(db, UID, &inventory, 1_760_000_000_000)?;
            crate::roster::save_captured(
                db,
                UID,
                &[preset_character("guid-anemo", "Anemo")],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let binding = |slot, guid: &str| crate::presets::PresetSlotBinding {
                slot,
                instance_guid: guid.into(),
                fingerprint: guid.into(),
                set_key: "AlphaSet".into(),
                rarity: 5,
                level: 20,
                main_stat_key: "hp".into(),
            };
            crate::presets::save_preset(
                db,
                &crate::presets::PresetDraft {
                    uid: UID.into(),
                    character_guid: "guid-anemo".into(),
                    config_id: "10000005".into(),
                    character_name: "Traveler".into(),
                    name: "已有配装".into(),
                    slots: vec![
                        binding(crate::presets::Slot::Flower, "missing-flower"),
                        binding(crate::presets::Slot::Sands, "missing-sands"),
                    ],
                },
            )?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "已有配装"
    );
    assert!(
        app.text("profile-character-detail-preset-0-slots")
            .contains("（缺失）")
    );

    app.press("profile-character-detail-preset-create");
    app.type_text("profile-preset-editor-name", "已有配装");
    app.press("profile-preset-editor-current-flower");
    app.press("profile-preset-editor-save");
    assert!(
        app.text("profile-preset-error")
            .contains("已存在同名圣遗物预设")
    );
    app.type_text("profile-preset-editor-name", "新配装");
    app.press("profile-preset-editor-save");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "已有配装"
    );
    assert_eq!(app.text("profile-character-detail-preset-1-name"), "新配装");

    app.press("profile-character-detail-preset-0-edit");
    assert!(app.has("profile-preset-editor"));
    let flower = app.text("profile-preset-editor-slot-flower-selected");
    assert!(flower.contains("（缺失）"));
    app.press("profile-preset-editor-warehouse-flower");
    assert!(!app.has("profile-preset-picker-artifact-1-summary"));
    app.press("profile-preset-picker-artifact-0-select");
    assert!(
        !app.text("profile-preset-editor-slot-flower-selected")
            .contains("（缺失）")
    );
    app.press("profile-preset-editor-clear-sands");
    app.press("profile-preset-editor-save");
    let slots = app.text("profile-character-detail-preset-0-slots");
    assert!(!slots.contains("（缺失）"));
    assert!(slots.contains("时之沙：空位（穿戴时保留当前装备）"));

    app.press("profile-character-detail-preset-0-delete");
    assert!(app.text("profile-preset-delete-body").contains("已有配装"));
    app.press("profile-preset-delete-cancel");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "已有配装"
    );
    app.press("profile-character-detail-preset-0-delete");
    app.press("profile-preset-delete-confirm");
    assert_eq!(app.text("profile-character-detail-preset-0-name"), "新配装");
    assert!(!app.has("profile-character-detail-preset-1-name"));

    let mut app = app.reopen(1200.0, 1100.0)?;
    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(app.text("profile-character-detail-preset-0-name"), "新配装");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn preset_actions_are_read_only_when_the_agent_is_offline_or_mismatched() -> Result<(), String> {
    const UID: &str = "123450511";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "version-mismatch",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[preset_character("guid-anemo", "Anemo")],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            crate::presets::save_preset(
                db,
                &crate::presets::PresetDraft {
                    uid: UID.into(),
                    character_guid: "guid-anemo".into(),
                    config_id: "10000005".into(),
                    character_name: "Traveler".into(),
                    name: "离线配装".into(),
                    slots: vec![crate::presets::PresetSlotBinding {
                        slot: crate::presets::Slot::Flower,
                        instance_guid: "offline-flower".into(),
                        fingerprint: "offline-flower".into(),
                        set_key: "AlphaSet".into(),
                        rarity: 5,
                        level: 20,
                        main_stat_key: "hp".into(),
                    }],
                },
            )?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "离线配装"
    );
    assert!(app.has("profile-character-detail-preset-readonly"));
    assert!(!app.has("profile-character-detail-preset-create"));
    assert!(app.has("profile-character-detail-preset-create-disabled"));
    assert!(!app.has("profile-character-detail-preset-0-edit"));
    assert!(!app.has("profile-character-detail-preset-0-delete"));

    app.set_proxy_status("connected");
    assert!(app.has("profile-character-detail-preset-create"));
    assert!(app.has("profile-character-detail-preset-0-edit"));
    assert!(app.has("profile-character-detail-preset-0-delete"));

    app.set_proxy_status("disconnected");
    assert!(!app.has("profile-character-detail-preset-0-edit"));
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "离线配装"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
fn wear_character(guid: &str, key: &str, element: &str) -> crate::roster::Character {
    crate::roster::Character {
        guid: Some(guid.into()),
        config_id: Some("10000005".into()),
        key: key.into(),
        element: Some(element.into()),
        level: 80,
        ascension: 5,
        constellation: 4,
        talent: crate::roster::Talent {
            auto: 6,
            skill: 7,
            burst: 8,
        },
    }
}

#[cfg(target_os = "windows")]
fn wear_binding(
    slot: crate::presets::Slot,
    guid: &str,
    fingerprint: &str,
) -> crate::presets::PresetSlotBinding {
    crate::presets::PresetSlotBinding {
        slot,
        instance_guid: guid.into(),
        fingerprint: fingerprint.into(),
        set_key: "AlphaSet".into(),
        rarity: 5,
        level: 20,
        main_stat_key: "hp".into(),
    }
}

#[cfg(target_os = "windows")]
fn save_wear_preset(
    db: &LocalDb,
    uid: &str,
    name: &str,
    slots: Vec<crate::presets::PresetSlotBinding>,
) -> Result<(), String> {
    save_wear_preset_for(db, uid, "1001", "10000005", "Traveler", name, slots).map(|_| ())
}

#[cfg(target_os = "windows")]
fn save_wear_preset_for(
    db: &LocalDb,
    uid: &str,
    character_guid: &str,
    config_id: &str,
    character_name: &str,
    name: &str,
    slots: Vec<crate::presets::PresetSlotBinding>,
) -> Result<i64, String> {
    crate::presets::save_preset(
        db,
        &crate::presets::PresetDraft {
            uid: uid.into(),
            character_guid: character_guid.into(),
            config_id: config_id.into(),
            character_name: character_name.into(),
            name: name.into(),
            slots,
        },
    )
}

#[cfg(target_os = "windows")]
fn enable_auto_wear_for_preset(db: &LocalDb, uid: &str, preset_id: i64) -> Result<(), String> {
    crate::presets::save_automation(
        db,
        uid,
        preset_id,
        &crate::presets::Automation {
            enabled: true,
            scene_ids: Vec::new(),
            team_members: Vec::new(),
        },
    )
}

#[cfg(target_os = "windows")]
fn enable_global_auto_wear(db: &LocalDb) -> Result<(), String> {
    crate::presets::save_global_auto_wear(
        db,
        crate::presets::AutoWear {
            enabled: true,
            risk_confirmed: true,
        },
    )
}

#[cfg(target_os = "windows")]
#[test]
fn preset_wear_reaches_current_and_other_character_and_keeps_empty_slots() -> Result<(), String> {
    const UID: &str = "123450711";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &format!("connected:{UID}"),
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            save_wear_preset(
                db,
                UID,
                "转移配装",
                vec![
                    wear_binding(crate::presets::Slot::Flower, "7001", "fp-7001"),
                    wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005"),
                ],
            )?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert!(app.has("profile-character-detail-preset-0-wear"));
    assert!(!app.has("profile-character-detail-preset-0-wear-disabled"));

    app.press("profile-character-detail-preset-0-wear");
    assert!(app.has("profile-character-detail-preset-0-wear-picker"));
    app.press("profile-character-detail-preset-0-wear-confirm");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：完成"
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-flower")
            .contains("已装备")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-plume")
            .contains("已装备")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-sands")
            .contains("空位：保留原装备")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-affected")
            .contains("安柏")
    );
    assert!(
        app.text("profile-character-detail-refreshed-flower")
            .contains("已装备")
    );

    app.press("profile-character-detail-preset-0-wear");
    app.press("profile-character-detail-preset-0-wear-target-1");
    app.press("profile-character-detail-preset-0-wear-confirm");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：完成"
    );

    let mut reopened = app.reopen(1200.0, 1100.0)?;
    reopened.press("nav-profile");
    reopened.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        reopened.text("profile-character-detail-preset-0-result"),
        "上次穿戴：完成"
    );
    assert!(
        reopened
            .text("profile-character-detail-preset-0-result-slot-flower")
            .contains("已装备")
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn preset_wear_reports_every_slot_and_persists_partial_and_failed_outcomes() -> Result<(), String> {
    const UID: &str = "123450712";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &format!("connected:{UID}"),
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            save_wear_preset(
                db,
                UID,
                "按件混合",
                vec![
                    wear_binding(crate::presets::Slot::Flower, "7001", "fp-7001"),
                    wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005"),
                    wear_binding(crate::presets::Slot::Sands, "7002", "fp-7002"),
                    wear_binding(crate::presets::Slot::Goblet, "7003", "fp-7003"),
                    wear_binding(crate::presets::Slot::Circlet, "7004", "fp-7004"),
                ],
            )?;
            save_wear_preset(
                db,
                UID,
                "全部失败",
                vec![
                    wear_binding(crate::presets::Slot::Sands, "7002", "fp-7002"),
                    wear_binding(crate::presets::Slot::Goblet, "7003", "fp-7003"),
                    wear_binding(crate::presets::Slot::Circlet, "7004", "fp-7004"),
                ],
            )?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    app.press("profile-character-detail-preset-0-wear");
    app.press("profile-character-detail-preset-0-wear-confirm");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：部分装备"
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-flower")
            .contains("已装备")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-plume")
            .contains("已装备")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-sands")
            .contains("缺失")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-goblet")
            .contains("指纹不符")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-circlet")
            .contains("游戏拒绝写入该实例")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-affected")
            .contains("安柏")
    );

    app.press("profile-character-detail-preset-1-wear");
    app.press("profile-character-detail-preset-1-wear-confirm");
    assert_eq!(
        app.text("profile-character-detail-preset-1-result"),
        "上次穿戴：失败"
    );

    let mut reopened = app.reopen(1200.0, 1100.0)?;
    reopened.press("nav-profile");
    reopened.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        reopened.text("profile-character-detail-preset-0-result"),
        "上次穿戴：部分装备"
    );
    assert_eq!(
        reopened.text("profile-character-detail-preset-1-result"),
        "上次穿戴：失败"
    );
    assert!(
        reopened
            .text("profile-character-detail-preset-0-result-slot-goblet")
            .contains("指纹不符")
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one fixture proves version mismatch, UID mismatch, missing UID, and invalid target gating"
)]
fn preset_wear_entry_disables_with_uid_proxy_and_target_reasons() -> Result<(), String> {
    const UID: &str = "123450713";

    let prepare = |db: &LocalDb| {
        seed_injection_enabled(db)?;
        crate::roster::save_captured(
            db,
            UID,
            &[
                wear_character("1001", "Traveler", "Anemo"),
                crate::roster::Character {
                    guid: None,
                    config_id: None,
                    key: "Traveler".into(),
                    element: Some("Geo".into()),
                    level: 80,
                    ascension: 5,
                    constellation: 4,
                    talent: crate::roster::Talent {
                        auto: 6,
                        skill: 7,
                        burst: 8,
                    },
                },
            ],
            1_760_000_000_000,
            1_760_000_000_100,
        )?;
        save_wear_preset(
            db,
            UID,
            "禁用检查",
            vec![wear_binding(
                crate::presets::Slot::Flower,
                "7001",
                "fp-7001",
            )],
        )?;
        db.select_uid(UID, false)?;
        Ok(())
    };

    let mut mismatched = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "version-mismatch",
        prepare,
    )?;
    mismatched.press("nav-profile");
    mismatched.press("roster-character-open-Traveler-Anemo");
    assert!(!mismatched.has("profile-character-detail-preset-0-wear"));
    assert!(
        mismatched
            .text("profile-character-detail-preset-0-wear-disabled")
            .contains("只读模式")
    );

    let mut different_uid = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected:999999999",
        prepare,
    )?;
    different_uid.press("nav-profile");
    different_uid.press("roster-character-open-Traveler-Anemo");
    assert!(!different_uid.has("profile-character-detail-preset-0-wear"));
    assert!(
        different_uid
            .text("profile-character-detail-preset-0-wear-disabled")
            .contains("不一致")
    );

    let mut no_uid = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        prepare,
    )?;
    no_uid.press("nav-profile");
    no_uid.press("roster-character-open-Traveler-Anemo");
    assert!(!no_uid.has("profile-character-detail-preset-0-wear"));
    assert!(
        no_uid
            .text("profile-character-detail-preset-0-wear-disabled")
            .contains("未上报")
    );

    let mut invalid_target = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &format!("connected:{UID}"),
        prepare,
    )?;
    invalid_target.press("nav-profile");
    invalid_target.press("roster-character-open-Traveler-Anemo");
    invalid_target.press("profile-character-detail-preset-0-wear");
    invalid_target.press("profile-character-detail-preset-0-wear-target-1");
    assert!(
        invalid_target
            .text("profile-character-detail-preset-0-wear-target-invalid")
            .contains("游戏角色不属于当前 UID")
    );
    assert!(!invalid_target.has("profile-character-detail-preset-0-wear-confirm"));
    invalid_target.press("profile-character-detail-preset-0-wear-cancel");
    assert!(!invalid_target.has("profile-character-detail-preset-0-wear-picker"));
    Ok(())
}

#[test]
fn mounted_pages_keep_unique_test_ids() -> Result<(), String> {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &["100000001".to_owned()],
    )?;
    for nav_id in [
        "nav-game",
        "nav-community",
        "nav-profile",
        "nav-wishes",
        "nav-inventory",
        "nav-achievements",
        "nav-plugins",
        "nav-settings",
        "nav-home",
    ] {
        app.press(nav_id);
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn seed_auto_wear_fixture(db: &LocalDb, uid: &str) -> Result<(), String> {
    seed_injection_enabled(db)?;
    crate::roster::save_captured(
        db,
        uid,
        &[
            wear_character("1001", "Traveler", "Anemo"),
            wear_character("1002", "Amber", "Pyro"),
            wear_character("1003", "Kaeya", "Cryo"),
            wear_character("1004", "Lisa", "Electro"),
            wear_character("1005", "Barbara", "Hydro"),
        ],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    save_wear_preset(
        db,
        uid,
        "自动配装",
        vec![
            wear_binding(crate::presets::Slot::Flower, "7001", "fp-7001"),
            wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005"),
        ],
    )?;
    db.select_uid(uid, false)?;
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_first_enable_risk_confirmation_and_offline_switch_gating() -> Result<(), String> {
    const UID: &str = "123450811";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "disconnected",
        |db| seed_auto_wear_fixture(db, UID),
    )?;

    // Global switch defaults off and cannot be enabled while offline.
    assert!(app.text("home-preset-auto-wear-state").contains("已关闭"));
    app.press("home-preset-auto-wear");
    assert!(!app.has("home-auto-wear-confirm-dialog"));
    assert!(app.text("home-preset-auto-wear-state").contains("已关闭"));

    // First online enable opens an independent risk confirmation dialog.
    app.set_proxy_status("connected");
    app.press("home-preset-auto-wear");
    assert!(app.has("home-auto-wear-confirm-dialog"));
    let body = app.text("home-auto-wear-confirm-body");
    assert!(body.contains("写入游戏内装备状态"));
    assert!(body.contains("移动其他角色正在使用的圣遗物"));
    assert!(body.contains("部分成功"));
    assert!(body.contains("启动器与游戏同时运行"));

    // Declining keeps the switch off and does not persist confirmation.
    app.press("home-auto-wear-confirm-cancel");
    assert!(!app.has("home-auto-wear-confirm-dialog"));
    assert_eq!(app.text("home-preset-auto-wear-state"), "已关闭");

    // Re-trying shows the dialog again; accepting persists across restarts.
    app.press("home-preset-auto-wear");
    assert!(app.has("home-auto-wear-confirm-dialog"));
    app.press("home-auto-wear-confirm-accept");
    assert!(!app.has("home-auto-wear-confirm-dialog"));
    assert_eq!(app.text("home-preset-auto-wear-state"), "已开启");

    // Closing and re-enabling does not repeat the risk confirmation.
    app.press("home-preset-auto-wear");
    assert_eq!(app.text("home-preset-auto-wear-state"), "已关闭");
    app.press("home-preset-auto-wear");
    assert!(!app.has("home-auto-wear-confirm-dialog"));
    assert_eq!(app.text("home-preset-auto-wear-state"), "已开启");

    // Turn on per-preset switch while online, then go offline: both switches can turn off but not on.
    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    app.press("profile-character-detail-preset-0-auto-toggle");
    assert_eq!(
        app.text("profile-character-detail-preset-0-automation"),
        "自动穿戴：已开启"
    );

    app.set_proxy_status("disconnected");
    app.press("profile-character-detail-preset-0-auto-toggle");
    assert!(
        app.text("profile-character-detail-preset-0-automation")
            .contains("未开启")
    );
    app.press("profile-character-detail-preset-0-auto-toggle");
    assert!(
        app.text("profile-character-detail-preset-0-automation")
            .contains("未开启")
    );

    app.press("nav-home");
    assert!(app.text("home-preset-auto-wear-state").contains("已开启"));
    app.press("home-preset-auto-wear");
    assert!(app.text("home-preset-auto-wear-state").contains("已关闭"));
    app.press("home-preset-auto-wear");
    assert!(app.text("home-preset-auto-wear-state").contains("已关闭"));

    // Confirmation state stays persisted across reopen.
    let mut reopened = app.reopen(1200.0, 1100.0)?;
    reopened.set_proxy_status("connected");
    reopened.press("home-preset-auto-wear");
    assert!(!reopened.has("home-auto-wear-confirm-dialog"));
    assert_eq!(reopened.text("home-preset-auto-wear-state"), "已开启");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_four_switch_combinations_only_run_when_both_enabled() -> Result<(), String> {
    const UID: &str = "123450812";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| seed_auto_wear_fixture(db, UID),
    )?;

    // 1) global off + preset off -> does not run.
    app.push_proxy_events(&[
        AgentEvent::UidReadable { uid: 123_450_812 },
        AgentEvent::SceneChanged { scene_id: 1001 },
    ]);
    assert_eq!(app.wear_commands(), Vec::new());

    // 2) global off + preset on -> does not run, preserves preset toggle.
    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    app.press("profile-character-detail-preset-0-auto-toggle");
    assert!(
        app.text("profile-character-detail-preset-0-automation")
            .contains("已开启")
    );
    app.push_proxy_events(&[AgentEvent::SceneChanged { scene_id: 1002 }]);
    assert_eq!(app.wear_commands(), Vec::new());

    // 3) global on + preset off -> does not run.
    app.press("profile-character-detail-preset-0-auto-toggle");
    app.press("nav-home");
    app.press("home-preset-auto-wear");
    app.press("home-auto-wear-confirm-accept");
    app.push_proxy_events(&[AgentEvent::SceneChanged { scene_id: 1003 }]);
    assert_eq!(app.wear_commands(), Vec::new());

    // 4) global on + preset on -> runs on next trigger and shows on home & preset card.
    app.press("nav-profile");
    app.press("profile-character-detail-preset-0-auto-toggle");
    app.push_proxy_events(&[AgentEvent::SceneChanged { scene_id: 1004 }]);
    assert_eq!(app.wear_commands().len(), 1);
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：完成"
    );
    app.press("nav-home");
    let home_result = app.text("home-preset-auto-result-value");
    assert!(home_result.contains(UID));
    assert!(home_result.contains("自动配装"));
    assert!(home_result.contains("完成"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_scene_and_team_conditions_ui_and_matching() -> Result<(), String> {
    const UID: &str = "123450813";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_auto_wear_fixture(db, UID)?;
            crate::presets::save_global_auto_wear(
                db,
                crate::presets::AutoWear {
                    enabled: true,
                    risk_confirmed: true,
                },
            )
        },
    )?;

    app.push_proxy_events(&[
        AgentEvent::UidReadable { uid: 123_450_813 },
        AgentEvent::SceneChanged { scene_id: 2001 },
    ]);
    assert_eq!(app.wear_commands(), Vec::new());

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    app.press("profile-character-detail-preset-0-auto-toggle");
    app.press("profile-character-detail-preset-0-auto-config");

    // Current scene add + dedup, manual add + dedup + remove.
    app.press("profile-character-detail-preset-0-scene-add-current");
    app.press("profile-character-detail-preset-0-scene-add-current");
    assert_eq!(
        app.text("profile-character-detail-preset-0-auto-scenes"),
        "场景条件：2001"
    );
    app.type_text("profile-character-detail-preset-0-scene-input", "3002");
    app.press("profile-character-detail-preset-0-scene-add");
    app.type_text("profile-character-detail-preset-0-scene-input", "3002");
    app.press("profile-character-detail-preset-0-scene-add");
    assert_eq!(
        app.text("profile-character-detail-preset-0-auto-scenes"),
        "场景条件：2001、3002"
    );
    app.press("profile-character-detail-preset-0-scene-remove-2001");
    assert_eq!(
        app.text("profile-character-detail-preset-0-auto-scenes"),
        "场景条件：3002"
    );

    // Team condition: up to 3 teammates, order-independent set matching.
    app.press("profile-character-detail-preset-0-team-member-0"); // Amber (1002)
    app.press("profile-character-detail-preset-0-team-member-1"); // Kaeya (1003)
    app.press("profile-character-detail-preset-0-team-member-2"); // Lisa (1004)
    app.press("profile-character-detail-preset-0-team-member-3"); // 4th rejected
    assert!(
        app.text("profile-preset-error")
            .contains("最多选择 3 名队友")
    );
    app.press("profile-character-detail-preset-0-team-member-2"); // deselect Lisa -> {1001, 1002, 1003}
    let team_label = app.text("profile-character-detail-preset-0-auto-team");
    assert!(team_label.contains("安柏") && team_label.contains("凯亚"));

    // Scene matches but team differs -> no wear.
    app.push_proxy_events(&[
        AgentEvent::SceneChanged { scene_id: 3002 },
        AgentEvent::TeamChanged {
            members: vec![1001, 1002],
        },
    ]);
    assert_eq!(app.wear_commands(), Vec::new());

    // Team matches in different order but scene differs -> no wear.
    app.push_proxy_events(&[
        AgentEvent::SceneChanged { scene_id: 9999 },
        AgentEvent::TeamChanged {
            members: vec![1003, 1001, 1002],
        },
    ]);
    assert_eq!(app.wear_commands(), Vec::new());

    // Both scene and order-independent team match -> wears once.
    app.push_proxy_events(&[AgentEvent::SceneChanged { scene_id: 3002 }]);
    assert_eq!(app.wear_commands().len(), 1);
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_triggers_on_uid_coalesces_changes_and_deduplicates_signatures() -> Result<(), String> {
    const UID: &str = "123450814";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let preset_id = crate::presets::save_preset(
                db,
                &crate::presets::PresetDraft {
                    uid: UID.into(),
                    character_guid: "1001".into(),
                    config_id: "10000005".into(),
                    character_name: "空".into(),
                    name: "部分结果配装".into(),
                    slots: vec![
                        wear_binding(crate::presets::Slot::Flower, "7001", "fp-7001"),
                        wear_binding(crate::presets::Slot::Sands, "7002", "fp-7002"),
                    ],
                },
            )?;
            crate::presets::save_automation(
                db,
                UID,
                preset_id,
                &crate::presets::Automation {
                    enabled: true,
                    scene_ids: Vec::new(),
                    team_members: Vec::new(),
                },
            )?;
            crate::presets::save_global_auto_wear(
                db,
                crate::presets::AutoWear {
                    enabled: true,
                    risk_confirmed: true,
                },
            )?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    // First readable UID evaluates once.
    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_814 }]);
    assert_eq!(app.wear_commands().len(), 1);
    assert!(
        app.text("home-preset-auto-result-value")
            .contains("部分装备")
    );

    // Duplicate UID event does not re-execute.
    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_814 }]);
    assert_eq!(app.wear_commands().len(), 1);

    // Consecutive scene/team events coalesce into a single evaluation.
    app.push_proxy_events(&[
        AgentEvent::SceneChanged { scene_id: 2001 },
        AgentEvent::SceneChanged { scene_id: 2002 },
        AgentEvent::TeamChanged {
            members: vec![1002, 1001],
        },
    ]);
    assert_eq!(app.wear_commands().len(), 2);

    // Same team set in another order and bounce back to the same scene do not re-execute.
    app.push_proxy_events(&[AgentEvent::TeamChanged {
        members: vec![1001, 1002],
    }]);
    app.push_proxy_events(&[
        AgentEvent::SceneChanged { scene_id: 3001 },
        AgentEvent::SceneChanged { scene_id: 2002 },
    ]);
    assert_eq!(app.wear_commands().len(), 2);

    // Both home and preset card keep the automatic result after reopening.
    let mut reopened = app.reopen(1200.0, 1100.0)?;
    assert!(
        reopened
            .text("home-preset-auto-result-value")
            .contains("部分装备")
    );
    reopened.press("nav-profile");
    reopened.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        reopened.text("profile-character-detail-preset-0-result"),
        "上次穿戴：部分装备"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_uses_actual_login_uid_ignores_browsed_uid_and_stops_on_exit() -> Result<(), String> {
    const ACTUAL_UID: &str = "123450815";
    const BROWSED_UID: &str = "123450816";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            // ACTUAL_UID intentionally has no achievements or roster synced to prove
            // automatic wear does not wait for profile or achievement synchronization.
            let actual_preset = crate::presets::save_preset(
                db,
                &crate::presets::PresetDraft {
                    uid: ACTUAL_UID.into(),
                    character_guid: "1001".into(),
                    config_id: "10000005".into(),
                    character_name: "空".into(),
                    name: "实际账号配装".into(),
                    slots: vec![wear_binding(
                        crate::presets::Slot::Flower,
                        "7001",
                        "fp-7001",
                    )],
                },
            )?;
            crate::presets::save_automation(
                db,
                ACTUAL_UID,
                actual_preset,
                &crate::presets::Automation {
                    enabled: true,
                    scene_ids: Vec::new(),
                    team_members: Vec::new(),
                },
            )?;
            crate::roster::save_captured(
                db,
                BROWSED_UID,
                &[wear_character("2001", "Amber", "Pyro")],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let browsed_preset = crate::presets::save_preset(
                db,
                &crate::presets::PresetDraft {
                    uid: BROWSED_UID.into(),
                    character_guid: "2001".into(),
                    config_id: "10000021".into(),
                    character_name: "安柏".into(),
                    name: "浏览账号配装".into(),
                    slots: vec![wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005")],
                },
            )?;
            crate::presets::save_automation(
                db,
                BROWSED_UID,
                browsed_preset,
                &crate::presets::Automation {
                    enabled: true,
                    scene_ids: Vec::new(),
                    team_members: Vec::new(),
                },
            )?;
            crate::presets::save_global_auto_wear(
                db,
                crate::presets::AutoWear {
                    enabled: true,
                    risk_confirmed: true,
                },
            )?;
            db.select_uid(BROWSED_UID, false)?;
            Ok(())
        },
    )?;

    // User is actively browsing BROWSED_UID while ACTUAL_UID logs in.
    app.press("nav-profile");
    assert_eq!(
        app.text("profile-active-uid"),
        format!("当前游戏 UID：{BROWSED_UID}")
    );
    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_815 }]);
    let commands = app.wear_commands();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].character_guid, 1001);

    app.press("nav-home");
    let home_result = app.text("home-preset-auto-result-value");
    assert!(home_result.contains(ACTUAL_UID));
    assert!(home_result.contains("实际账号配装"));
    assert!(!home_result.contains("浏览账号配装"));

    // Exiting the launcher disconnects the proxy pipe and stops further execution.
    let control = app.proxy_control();
    assert!(!control.is_disconnected());
    app.quit();
    assert!(control.is_disconnected());
    app.push_proxy_events(&[
        AgentEvent::SceneChanged { scene_id: 9001 },
        AgentEvent::TeamChanged {
            members: vec![1001, 1002],
        },
    ]);
    assert_eq!(control.wear_commands().len(), 1);
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_shared_instance_conflict_abandons_group_and_persists() -> Result<(), String> {
    const UID: &str = "123450817";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let first = save_wear_preset_for(
                db,
                UID,
                "1001",
                "10000005",
                "Traveler",
                "共享甲",
                vec![
                    wear_binding(crate::presets::Slot::Flower, "7001", "fp-7001"),
                    wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005"),
                ],
            )?;
            let second = save_wear_preset_for(
                db,
                UID,
                "1002",
                "10000021",
                "Amber",
                "共享乙",
                vec![wear_binding(
                    crate::presets::Slot::Flower,
                    "7001",
                    "fp-7001",
                )],
            )?;
            enable_auto_wear_for_preset(db, UID, first)?;
            enable_auto_wear_for_preset(db, UID, second)?;
            enable_global_auto_wear(db)?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_817 }]);
    assert_eq!(app.wear_commands(), Vec::new());

    let home_result = app.text("home-preset-auto-result-value");
    assert!(home_result.contains("整组放弃"));
    assert!(home_result.contains("共享甲"));
    assert!(home_result.contains("共享乙"));
    assert!(home_result.contains("共享 1 件圣遗物"));

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：冲突放弃"
    );
    let first_conflict = app.text("profile-character-detail-preset-0-result-conflicts");
    assert!(first_conflict.contains("共享乙"));
    assert!(first_conflict.contains("共享 1 件圣遗物"));
    assert_eq!(
        app.text("profile-character-detail-preset-0-result-slot-flower"),
        "生之花：冲突：整组放弃，未写入游戏"
    );

    app.press("profile-character-detail-back");
    app.press("roster-character-open-Amber-Pyro");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：冲突放弃"
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-conflicts")
            .contains("共享甲")
    );

    let mut reopened = app.reopen(1200.0, 1100.0)?;
    let reopened_home = reopened.text("home-preset-auto-result-value");
    assert!(reopened_home.contains("整组放弃"));
    assert!(reopened_home.contains("共享 1 件圣遗物"));
    reopened.press("nav-profile");
    reopened.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        reopened.text("profile-character-detail-preset-0-result"),
        "上次穿戴：冲突放弃"
    );
    assert!(
        reopened
            .text("profile-character-detail-preset-0-result-conflicts")
            .contains("共享乙")
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_same_character_conflict_abandons_group_with_reason() -> Result<(), String> {
    const UID: &str = "123450818";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[wear_character("1001", "Traveler", "Anemo")],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let first = save_wear_preset_for(
                db,
                UID,
                "1001",
                "10000005",
                "Traveler",
                "同角色甲",
                vec![wear_binding(
                    crate::presets::Slot::Flower,
                    "7001",
                    "fp-7001",
                )],
            )?;
            let second = save_wear_preset_for(
                db,
                UID,
                "1001",
                "10000005",
                "Traveler",
                "同角色乙",
                vec![wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005")],
            )?;
            enable_auto_wear_for_preset(db, UID, first)?;
            enable_auto_wear_for_preset(db, UID, second)?;
            enable_global_auto_wear(db)?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_818 }]);
    assert_eq!(app.wear_commands(), Vec::new());

    let home_result = app.text("home-preset-auto-result-value");
    assert!(home_result.contains("整组放弃"));
    assert!(home_result.contains("同一角色命中"));
    assert!(home_result.contains("同角色甲"));
    assert!(home_result.contains("同角色乙"));

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：冲突放弃"
    );
    let first_conflict = app.text("profile-character-detail-preset-0-result-conflicts");
    assert!(first_conflict.contains("同角色乙"));
    assert!(first_conflict.contains("同一角色命中"));
    assert!(
        app.text("profile-character-detail-preset-1-result-conflicts")
            .contains("同角色甲")
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_non_conflicting_presets_apply_independently_without_rollback() -> Result<(), String> {
    const UID: &str = "123450819";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let success = save_wear_preset_for(
                db,
                UID,
                "1001",
                "10000005",
                "Traveler",
                "独立成功",
                vec![wear_binding(
                    crate::presets::Slot::Flower,
                    "7001",
                    "fp-7001",
                )],
            )?;
            let failure = save_wear_preset_for(
                db,
                UID,
                "1002",
                "10000021",
                "Amber",
                "独立失败",
                vec![wear_binding(
                    crate::presets::Slot::Circlet,
                    "7004",
                    "fp-7004",
                )],
            )?;
            enable_auto_wear_for_preset(db, UID, success)?;
            enable_auto_wear_for_preset(db, UID, failure)?;
            enable_global_auto_wear(db)?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_819 }]);
    let commands = app.wear_commands();
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0].character_guid, 1001);
    assert_eq!(commands[1].character_guid, 1002);

    let home_result = app.text("home-preset-auto-result-value");
    assert!(!home_result.contains("整组放弃"));
    assert!(home_result.contains("独立成功"));
    assert!(home_result.contains("完成"));
    assert!(home_result.contains("独立失败"));
    assert!(home_result.contains("失败"));

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：完成"
    );
    app.press("profile-character-detail-back");
    app.press("roster-character-open-Amber-Pyro");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：失败"
    );

    let mut reopened = app.reopen(1200.0, 1100.0)?;
    let reopened_home = reopened.text("home-preset-auto-result-value");
    assert!(reopened_home.contains("独立成功"));
    assert!(reopened_home.contains("完成"));
    assert!(reopened_home.contains("独立失败"));
    assert!(reopened_home.contains("失败"));
    reopened.press("nav-profile");
    reopened.press("roster-character-open-Amber-Pyro");
    assert_eq!(
        reopened.text("profile-character-detail-preset-0-result"),
        "上次穿戴：失败"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_missing_shared_instance_still_conflicts() -> Result<(), String> {
    const UID: &str = "123450820";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let first = save_wear_preset_for(
                db,
                UID,
                "1001",
                "10000005",
                "Traveler",
                "缺失甲",
                vec![wear_binding(
                    crate::presets::Slot::Flower,
                    "7999",
                    "fp-7999",
                )],
            )?;
            let second = save_wear_preset_for(
                db,
                UID,
                "1002",
                "10000021",
                "Amber",
                "缺失乙",
                vec![wear_binding(crate::presets::Slot::Plume, "7999", "fp-7999")],
            )?;
            enable_auto_wear_for_preset(db, UID, first)?;
            enable_auto_wear_for_preset(db, UID, second)?;
            enable_global_auto_wear(db)?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_820 }]);
    assert_eq!(app.wear_commands(), Vec::new());

    let home_result = app.text("home-preset-auto-result-value");
    assert!(home_result.contains("整组放弃"));
    assert!(home_result.contains("共享 1 件圣遗物"));

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：冲突放弃"
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-conflicts")
            .contains("共享 1 件圣遗物")
    );
    Ok(())
}

fn srgb_channel_luminance(channel: f32) -> f64 {
    let c = f64::from(channel);
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(color: Hsla) -> f64 {
    let rgba: Rgba = color.into();
    0.2126 * srgb_channel_luminance(rgba.r)
        + 0.7152 * srgb_channel_luminance(rgba.g)
        + 0.0722 * srgb_channel_luminance(rgba.b)
}

fn contrast_ratio(a: Hsla, b: Hsla) -> f64 {
    let l1 = relative_luminance(a);
    let l2 = relative_luminance(b);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn theme_tokens_satisfy_wcag_aa_and_surface_hierarchy() {
    let tokens = [
        ("PAPER", PAPER),
        ("SURFACE", SURFACE),
        ("CARD", CARD),
        ("BORDER", BORDER),
        ("INK", INK),
        ("BODY_INK", BODY_INK),
        ("MUTED_INK", MUTED_INK),
        ("ACCENT", ACCENT),
        ("PRIMARY_BG", PRIMARY_BG),
        ("PRIMARY_INK", PRIMARY_INK),
        ("CONTROL", CONTROL),
        ("TABLE_HEADER", TABLE_HEADER),
        ("NAV_ACTIVE_BG", NAV_ACTIVE_BG),
        ("NAV_ACTIVE_INK", NAV_ACTIVE_INK),
        ("TOOLTIP_BG", genshin_go_ui::tokens::TOOLTIP_BG),
        ("TOOLTIP_INK", genshin_go_ui::tokens::TOOLTIP_INK),
    ];

    for (name, token) in tokens {
        assert_ne!(
            token.light, token.dark,
            "core theme token {name} must define distinct light and dark colors"
        );
    }

    let text_pairs = [
        ("INK/PAPER", INK, PAPER),
        ("INK/SURFACE", INK, SURFACE),
        ("INK/CARD", INK, CARD),
        ("BODY_INK/PAPER", BODY_INK, PAPER),
        ("BODY_INK/CARD", BODY_INK, CARD),
        ("MUTED_INK/PAPER", MUTED_INK, PAPER),
        ("MUTED_INK/CARD", MUTED_INK, CARD),
        ("PRIMARY_INK/PRIMARY_BG", PRIMARY_INK, PRIMARY_BG),
        (
            "NAV_ACTIVE_INK/NAV_ACTIVE_BG",
            NAV_ACTIVE_INK,
            NAV_ACTIVE_BG,
        ),
        (
            "TOOLTIP_INK/TOOLTIP_BG",
            genshin_go_ui::tokens::TOOLTIP_INK,
            genshin_go_ui::tokens::TOOLTIP_BG,
        ),
    ];

    for (pair, fg, bg) in text_pairs {
        let light_ratio = contrast_ratio(fg.light, bg.light);
        let dark_ratio = contrast_ratio(fg.dark, bg.dark);
        assert!(
            light_ratio >= 4.5,
            "{pair} light contrast {light_ratio:.2} is below WCAG AA 4.5"
        );
        assert!(
            dark_ratio >= 4.5,
            "{pair} dark contrast {dark_ratio:.2} is below WCAG AA 4.5"
        );
    }

    assert!(
        relative_luminance(CARD.light) > relative_luminance(PAPER.light),
        "light CARD must be brighter than light PAPER"
    );
    assert!(
        relative_luminance(PAPER.dark) < relative_luminance(SURFACE.dark)
            && relative_luminance(SURFACE.dark) < relative_luminance(CARD.dark),
        "dark surface luminance must ascend PAPER < SURFACE < CARD"
    );
}

#[test]
fn settings_appearance_updates_in_place_via_topbar_toggle() -> Result<(), String> {
    for (width, height) in [(1040.0, 720.0), (760.0, 600.0)] {
        let mut app = LayoutHarness::open_persisting(
            width,
            height,
            Vec::new(),
            Some(PathBuf::from(r"D:\Genshin")),
            &[],
        )?;
        app.press("nav-settings");
        app.press("theme-option-light");
        assert_eq!(app.label("launcher-theme-toggle"), "切换深色模式");

        app.press("launcher-theme-toggle");
        assert_eq!(
            app.label("launcher-theme-toggle"),
            "切换浅色模式",
            "topbar toggle must switch theme in place without leaving Settings"
        );
        app.assert_prefix_within_viewport("settings-", width);
        app.assert_prefix_within_viewport("theme-option-", width);

        app.press("launcher-theme-toggle");
        assert_eq!(
            app.label("launcher-theme-toggle"),
            "切换深色模式",
            "second topbar toggle must restore light mode"
        );

        app.press("theme-option-system");
        let followed = app.label("launcher-theme-toggle");
        assert!(
            followed == "切换浅色模式" || followed == "切换深色模式",
            "follow-system must resolve to a concrete host appearance: {followed}"
        );
        assert_eq!(
            settings_document(&app.root.0)?
                .get("appearance")
                .and_then(|value| value.get("theme"))
                .and_then(serde_json::Value::as_str),
            Some("system")
        );
    }
    Ok(())
}

fn settings_document(root: &Path) -> Result<serde_json::Value, String> {
    let text = std::fs::read_to_string(root.join("settings.json"))
        .map_err(|error| format!("read settings: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("parse settings: {error}"))
}

#[test]
fn startup_card_reads_system_login_item_and_applies_changes() -> Result<(), String> {
    seed_login_item(LoginItemState::Disabled);
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.run_tasks();

    assert!(app.has("startup-launch-at-login"));
    assert!(
        app.text("startup-login-status").contains("未开启"),
        "{}",
        app.text("startup-login-status")
    );

    app.press("startup-launch-at-login");
    app.run_tasks();
    assert_eq!(app.login_item_calls(), vec![true]);
    assert_eq!(app.login_item_state(), LoginItemState::Enabled);
    assert!(
        app.text("startup-login-status").contains("已开启"),
        "{}",
        app.text("startup-login-status")
    );

    app.press("startup-launch-at-login");
    app.run_tasks();
    assert_eq!(app.login_item_calls(), vec![true, false]);
    assert_eq!(app.login_item_state(), LoginItemState::Disabled);
    assert!(
        app.text("startup-login-status").contains("未开启"),
        "{}",
        app.text("startup-login-status")
    );

    // An external change to the system login item is read again on refresh;
    // the stored settings never cache it.
    app.set_system_login_item(LoginItemState::Enabled);
    app.press("startup-login-refresh");
    app.run_tasks();
    assert_eq!(app.login_item_calls(), vec![true, false]);
    assert!(
        app.text("startup-login-status").contains("已开启"),
        "{}",
        app.text("startup-login-status")
    );
    Ok(())
}

#[test]
fn startup_card_explains_an_unavailable_login_item_without_calling_it() -> Result<(), String> {
    seed_login_item(LoginItemState::Unavailable);
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.run_tasks();

    assert!(
        app.text("startup-login-status").contains("不可用"),
        "{}",
        app.text("startup-login-status")
    );
    app.press("startup-launch-at-login");
    app.run_tasks();
    assert_eq!(app.login_item_calls(), Vec::<bool>::new());
    assert!(
        app.text("startup-login-status").contains("不可用"),
        "{}",
        app.text("startup-login-status")
    );
    Ok(())
}

#[test]
fn settings_appearance_and_update_preferences_survive_reopen() -> Result<(), String> {
    let mut app = LayoutHarness::open_persisting(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.press("theme-option-dark");
    app.press("sidebar-option-collapsed");
    app.press("startup-close-tray");
    app.press("settings-tab-library");
    app.press("encyclopedia-auto-check");

    let stored = settings_document(&app.root.0)?;
    assert_eq!(
        stored
            .get("appearance")
            .and_then(|value| value.get("theme"))
            .and_then(serde_json::Value::as_str),
        Some("dark")
    );
    assert_eq!(
        stored
            .get("appearance")
            .and_then(|value| value.get("sidebar_collapsed"))
            .and_then(serde_json::Value::as_bool),
        Some(true)
    );
    assert_eq!(
        stored
            .get("startup")
            .and_then(|value| value.get("on_close"))
            .and_then(serde_json::Value::as_str),
        Some("tray")
    );
    assert_eq!(
        stored
            .get("updates")
            .and_then(|value| value.get("encyclopedia"))
            .and_then(|value| value.get("auto_check"))
            .and_then(serde_json::Value::as_bool),
        Some(false)
    );

    let reopened = app.reopen(1040.0, 720.0)?;
    assert_eq!(reopened.label("launcher-theme-toggle"), "切换浅色模式");
    assert_eq!(reopened.label("launcher-sidebar-toggle"), "展开侧栏");
    reopened.assert_prefix_within_viewport("launcher-", 1040.0);
    Ok(())
}

#[test]
fn a_failed_settings_write_keeps_the_previous_signal_value() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared_persisting(1040.0, 720.0, Vec::new(), None, |db| {
        let path = db.app_data().settings_path();
        std::fs::create_dir(&path).map_err(|error| error.to_string())?;
        std::fs::write(path.join("blocks-replacement"), b"not a settings file")
            .map_err(|error| error.to_string())
    })?;

    assert_eq!(app.label("launcher-theme-toggle"), "切换深色模式");
    app.press("nav-settings");
    app.press("theme-option-dark");
    assert_eq!(
        app.label("launcher-theme-toggle"),
        "切换深色模式",
        "a failed save must roll the theme signal back"
    );
    assert!(
        app.text("settings-notice").contains("设置未保存"),
        "the page must explain the failed save: {}",
        app.text("settings-notice")
    );
    Ok(())
}

#[test]
fn layout_contract_presses_do_not_depend_on_settings_persistence() -> Result<(), String> {
    // A directory where `settings.json` would be: any load or save fails.
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, |db| {
        std::fs::create_dir(db.app_data().settings_path()).map_err(|error| error.to_string())
    })?;

    let mut expanded = None;
    app.assert_sidebar_contract("layout expanded", 1040.0, false, &mut expanded);
    app.set_dark(true);
    app.set_sidebar_collapsed(true);
    app.assert_sidebar_contract("layout collapsed", 1040.0, true, &mut expanded);
    app.press("nav-settings");
    assert!(
        !app.has("settings-notice"),
        "layout contracts must not surface a settings persistence notice"
    );
    Ok(())
}

#[test]
fn about_page_uses_the_resolved_application_version() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.press("settings-tab-about");
    assert_eq!(
        app.text("about-version"),
        format!("版本 {}", crate::app_version::version())
    );
    Ok(())
}

#[test]
fn about_page_lists_five_license_entries_in_every_appearance_form() -> Result<(), String> {
    const ENTRIES: [(&str, &str, &str, &str); 5] = [
        (
            "about-license-genshin-db",
            "about-license-genshin-db-badge",
            "theBowja/genshin-db",
            "MIT License",
        ),
        (
            "about-license-snap-metadata",
            "about-license-snap-metadata-badge",
            "SnapHutaoRemasteringProject/Snap.Metadata",
            "MIT License",
        ),
        (
            "about-license-genshin-optimizer",
            "about-license-genshin-optimizer-badge",
            "frzyc/genshin-optimizer",
            "MIT License",
        ),
        (
            "about-license-anime-game-data",
            "about-license-anime-game-data-badge",
            "DimbreathBot/AnimeGameData",
            "数据致谢",
        ),
        (
            "about-license-auto-artifactarium",
            "about-license-auto-artifactarium-badge",
            "auto-artifactarium",
            "MIT License",
        ),
    ];

    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.assert_page_ui_contract(
        "nav-settings",
        "系统设置",
        "settings-",
        PageDataState::Empty,
    );
    app.press("settings-tab-about");

    for (entry_id, badge_id, name, badge) in ENTRIES {
        assert!(app.has(entry_id), "关于页缺少 {name}");
        assert!(app.has(badge_id), "关于页缺少 {name} 的许可标签");
        let text = app.text(entry_id);
        assert!(text.contains(name), "{entry_id} 缺少项目名：{text}");
        assert!(text.contains(badge), "{entry_id} 缺少标签 {badge}：{text}");
    }
    let visible = app.visible_texts();
    assert_eq!(
        visible.iter().filter(|text| *text == "MIT License").count(),
        4,
        "应恰好有 4 条 MIT 许可"
    );
    assert_eq!(
        visible.iter().filter(|text| *text == "数据致谢").count(),
        1,
        "应恰好有 1 条中性数据致谢"
    );
    assert!(
        !app.text("about-license-anime-game-data")
            .contains("MIT License"),
        "AnimeGameData 只能标注数据致谢"
    );

    for (width, height) in [(1040.0, 720.0), (760.0, 600.0)] {
        app.set_viewport(width, height);
        let mut expanded = None;
        for dark in [false, true] {
            app.set_dark(dark);
            for collapsed in [false, true] {
                app.set_sidebar_collapsed(collapsed);
                let label = format!("关于页 {width} 宽 / 深色={dark} / 仅图标={collapsed}");
                app.assert_sidebar_contract(&label, width, collapsed, &mut expanded);
                app.assert_prefix_within_viewport("about-", width);
                app.assert_no_technical_jargon(&label);
                let frames = ENTRIES
                    .iter()
                    .map(|(entry_id, ..)| app.absolute_frame(entry_id))
                    .collect::<Vec<_>>();
                for window in frames.windows(2) {
                    assert!(
                        window[0].origin.y.0 + window[0].size.height.0
                            <= window[1].origin.y.0 + 0.5,
                        "{label}: 许可条目发生重叠"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn general_data_controls_stay_read_only_and_report_an_unsupported_host() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    let size = app.text("settings-database-size");
    assert!(
        size.ends_with(" B") || size.ends_with(" KB") || size.ends_with(" MB"),
        "database size must be readable text: {size}"
    );
    assert!(!app.has("settings-clear-data"));
    app.press("settings-open-data-directory");
    assert!(
        app.text("settings-data-message")
            .contains("无法打开数据目录"),
        "the headless host must report the unsupported action: {}",
        app.text("settings-data-message")
    );
    Ok(())
}

#[test]
fn general_log_controls_stay_local_and_advanced_options_are_collapsed() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared_persisting(1040.0, 720.0, Vec::new(), None, |db| {
        let root = db.app_data().root();
        let updates = root.join("updates");
        std::fs::create_dir_all(&updates).map_err(|error| error.to_string())?;
        std::fs::write(updates.join("state.json"), br#"{"phase":"available"}"#)
            .map_err(|error| error.to_string())?;
        std::fs::write(updates.join("1.0.1.zip"), b"archive").map_err(|error| error.to_string())?;
        Ok(())
    })?;
    app.press("nav-settings");

    let logs = app.text("settings-log-directory");
    assert!(
        logs.ends_with("logs"),
        "log directory must be visible: {logs}"
    );
    assert!(
        app.text("settings-diagnostics-note")
            .contains("保存位置由你选择"),
        "export must explain the local save location"
    );
    assert!(!app.has("settings-clear-data"));
    assert!(app.has("settings-export-diagnostics"));
    assert!(
        !app.has("settings-log-level-note"),
        "advanced options must start collapsed"
    );

    app.press("settings-open-log-directory");
    assert!(
        app.text("settings-data-message")
            .contains("无法打开日志文件夹"),
        "the headless host must report the unsupported action: {}",
        app.text("settings-data-message")
    );

    app.press("settings-advanced-toggle");
    assert!(app.has("settings-log-level-note"));
    app.press("log-level-debug");
    assert_eq!(log::max_level(), log::LevelFilter::Debug);
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/logging/level")
            .and_then(serde_json::Value::as_str),
        Some("debug")
    );
    assert!(app.text("settings-log-level-note").contains("调试"));

    app.press("settings-advanced-open-logs");
    assert!(
        app.text("settings-advanced-message")
            .contains("无法打开日志文件夹"),
        "the headless host must report the unsupported action: {}",
        app.text("settings-advanced-message")
    );

    app.press("settings-reset-update-state");
    assert!(app.has("update-state-reset-dialog"));
    app.press("update-state-reset-confirm");
    assert!(!app.root.0.join("updates/state.json").exists());
    assert!(app.root.0.join("updates/1.0.1.zip").is_file());
    assert!(
        app.text("settings-advanced-message")
            .contains("已重置更新状态"),
        "reset must report what stayed on disk: {}",
        app.text("settings-advanced-message")
    );
    Ok(())
}

#[cfg(target_os = "windows")]
fn write_good_materials_fixture(
    path: &Path,
    uid: &str,
    captured_at: &str,
    mora: u32,
) -> Result<(), String> {
    let value = serde_json::json!({
        "format": "GOOD",
        "version": 3,
        "source": "Test-Export",
        "metadata": {
            "uid": uid,
            "capturedAt": captured_at
        },
        "materials": { "Mora": mora }
    });
    std::fs::write(
        path,
        serde_json::to_vec(&value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

#[cfg(target_os = "windows")]
fn backup_paths_from_message(message: &str) -> Vec<PathBuf> {
    message
        .split_once("备份：")
        .map_or_else(Vec::new, |(_, paths)| {
            paths
                .split('、')
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .collect()
        })
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one seeded inventory proves browsing, search, sorting, GOOD import, backup, history, cancellation, and UID isolation"
)]
fn inventory_browses_searches_sorts_imports_and_keeps_per_uid_history() -> Result<(), String> {
    const UID_A: &str = "123450901";
    const UID_B: &str = "123450902";
    const CAPTURED_MS: i64 = 1_760_000_000_000;

    let mut app = LayoutHarness::open_prepared(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            let inventory = crate::inventory::archive::Inventory {
                weapons: vec![
                    crate::inventory::archive::Weapon {
                        key: "DullBlade".into(),
                        level: 20,
                        ascension: 1,
                        refinement: 1,
                        location: None,
                        lock: Some(false),
                        extra: std::collections::BTreeMap::default(),
                    },
                    crate::inventory::archive::Weapon {
                        key: "Absolution".into(),
                        level: 60,
                        ascension: 3,
                        refinement: 1,
                        location: Some("Traveler".into()),
                        lock: Some(true),
                        extra: std::collections::BTreeMap::default(),
                    },
                    crate::inventory::archive::Weapon {
                        key: "AmosBow".into(),
                        level: 70,
                        ascension: 4,
                        refinement: 1,
                        location: None,
                        lock: Some(false),
                        extra: std::collections::BTreeMap::default(),
                    },
                ],
                artifacts: vec![preset_artifact(
                    "GladiatorsFinale",
                    "flower",
                    20,
                    "hp",
                    Some("Traveler"),
                    &[("critRate_", 6.6)],
                )],
                materials: std::collections::BTreeMap::from([("Mora".into(), 100)]),
            };
            crate::inventory::save_captured_inventory(db, UID_A, &inventory, CAPTURED_MS)?;
            db.select_uid(UID_B, true)?;
            db.select_uid(UID_A, false)?;
            Ok(())
        },
    )?;

    let path = app.root.0.join("good-materials.json");
    write_good_materials_fixture(&path, UID_A, "2026-10-09T08:00:00+08:00", 500)?;

    app.press("nav-inventory");
    assert!(app.text("inventory-status-strip").contains(
        &crate::inventory::archive::CaptureTime::format_display(
            &crate::inventory::archive::CaptureTime::from_millis(CAPTURED_MS)?.original,
        )
    ));
    assert!(app.text("inventory-summary").contains("武器 · 共 3 项"));
    assert!(app.text("inventory-weapon-title-0").contains("赦罪"));
    assert!(
        app.text("inventory-weapon-detail-0")
            .contains("装备于 旅行者")
    );
    assert!(!app.text("inventory-weapon-detail-0").contains("Traveler"));

    app.type_text("inventory-search", "弓");
    assert!(app.text("inventory-summary").contains("共 1 项"));
    assert!(app.text("inventory-weapon-title-0").contains("阿莫斯之弓"));
    app.type_text("inventory-search", "5星");
    assert!(app.text("inventory-summary").contains("共 2 项"));

    app.press("inventory-category-artifacts");
    assert!(
        app.text("inventory-artifact-title-0")
            .contains("角斗士的终幕礼")
    );
    assert!(
        app.text("inventory-artifact-detail-0")
            .contains("装备于 旅行者")
    );
    assert!(!app.text("inventory-artifact-detail-0").contains("Traveler"));
    app.press("inventory-sort-name");
    assert!(app.text("inventory-summary").contains("名称"));

    app.press("inventory-category-materials");
    app.type_text("inventory-search", "");
    assert_eq!(app.text("inventory-material-title-0"), "摩拉");
    assert_eq!(app.text("inventory-material-subtitle-0"), "数量 100");

    app.press("inventory-import-toggle");
    app.type_text("inventory-file", &path.to_string_lossy());
    app.press("inventory-import-read");
    assert_eq!(
        app.text("inventory-import-message"),
        "",
        "GOOD file should load without error"
    );
    assert!(
        app.text("inventory-import-source")
            .contains("Test-Export · 格式 v3")
    );
    assert!(app.text("inventory-import-uid").contains(UID_A));
    assert!(
        app.text("inventory-import-captured-at")
            .contains("2026-10-09 08:00")
    );
    assert_eq!(app.text("inventory-import-timezone"), "时区：+08:00");
    assert_eq!(app.text("inventory-import-coverage"), "覆盖类别：材料");

    app.press(&format!("inventory-import-preview-{UID_A}"));
    assert!(
        app.text("inventory-import-preview-summary")
            .contains("材料 1 种")
    );
    app.press("inventory-import-cancel");
    assert!(
        app.text("inventory-import-message")
            .contains("已取消背包快照导入")
    );
    assert!(
        app.has("inventory-material-subtitle-0"),
        "inventory ids after cancel: {:?}",
        app.ids
            .keys()
            .filter(|id| id.starts_with("inventory-"))
            .collect::<Vec<_>>()
    );
    assert_eq!(app.text("inventory-material-subtitle-0"), "数量 100");

    app.type_text("inventory-file", &path.to_string_lossy());
    app.press("inventory-import-read");
    app.press(&format!("inventory-import-preview-{UID_A}"));
    app.press("inventory-import-confirm");
    let message = app.text("inventory-import-message");
    assert!(message.contains(&format!("已导入 UID {UID_A} 的背包快照")));
    let backups = backup_paths_from_message(&message);
    assert!(!backups.is_empty() && backups.iter().all(|path| path.is_file()));
    app.press("inventory-category-weapons");
    assert!(app.has("inventory-weapon-title-0"));
    app.press("inventory-category-artifacts");
    assert!(
        app.text("inventory-artifact-title-0")
            .contains("角斗士的终幕礼")
    );
    app.press("inventory-category-materials");
    assert_eq!(app.text("inventory-material-subtitle-0"), "数量 500");

    app.press("inventory-history-toggle");
    app.press("inventory-history-1");
    assert!(app.text("inventory-status-strip").contains("2025-"));
    app.press("inventory-history-0");
    assert!(
        app.text("inventory-status-strip")
            .contains("2026-10-09 08:00")
    );

    app.press("nav-profile");
    app.press(&format!("profile-switch-uid-{UID_B}"));
    app.press("nav-inventory");
    assert!(!app.has("inventory-summary"));
    assert!(app.text("launcher-content").contains("暂无背包快照"));
    app.press("nav-profile");
    app.press(&format!("profile-switch-uid-{UID_A}"));
    app.press("nav-inventory");
    assert!(app.has("inventory-summary"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn growth_lists_traveler_elements_from_the_pack_and_loads_legacy_plans() -> Result<(), String> {
    const UID: &str = "123450913";

    let mut app = LayoutHarness::open_prepared(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            db.select_uid(UID, true)?;
            crate::growth::seed_character_plan_for_test(
                db,
                UID,
                "traveler-702",
                (1, 0, 1),
                (40, 1, 1),
            )?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("profile-tab-growth");
    assert!(app.has("growth-plan-growth-traveler-702"));
    app.press("growth-plan-growth-traveler-702");
    let editor = app.text("launcher-content");
    assert!(editor.contains("旅行者（火元素）的养成计划"), "{editor}");
    assert!(editor.contains("摩拉 · 需求"), "{editor}");

    app.type_text("growth-search", "旅行者");
    let picker = app.text("launcher-content");
    for element in ["风", "岩", "雷", "水", "火", "冰", "草"] {
        assert!(
            picker.contains(&format!("规划旅行者（{element}元素）")),
            "missing {element} Traveler depot: {picker}"
        );
    }
    app.type_text("growth-search", "奇偶");
    let picker = app.text("launcher-content");
    assert!(picker.contains("规划奇偶·男性"), "{picker}");
    assert!(picker.contains("规划奇偶·女性"), "{picker}");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn inventory_and_roster_links_open_typed_library_details() -> Result<(), String> {
    const UID: &str = "123450914";

    let mut app = LayoutHarness::open_prepared(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            db.select_uid(UID, true)?;
            let inventory = crate::inventory::archive::Inventory {
                weapons: vec![crate::inventory::archive::Weapon {
                    key: "DullBlade".into(),
                    level: 20,
                    ascension: 1,
                    refinement: 1,
                    location: None,
                    lock: Some(false),
                    extra: std::collections::BTreeMap::default(),
                }],
                artifacts: Vec::new(),
                materials: std::collections::BTreeMap::default(),
            };
            crate::inventory::save_captured_inventory(db, UID, &inventory, 1_760_000_000_000)?;
            crate::roster::save_captured(
                db,
                UID,
                &[crate::roster::Character {
                    guid: Some("guid-anemo".into()),
                    config_id: Some("10000005".into()),
                    key: "Traveler".into(),
                    element: Some("Anemo".into()),
                    level: 80,
                    ascension: 5,
                    constellation: 4,
                    talent: crate::roster::Talent {
                        auto: 6,
                        skill: 7,
                        burst: 8,
                    },
                }],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            Ok(())
        },
    )?;

    app.press("nav-inventory");
    app.press("inventory-weapon-link-dullblade-0");
    assert!(app.has("encyclopedia-detail-weapons-dullblade"));
    assert!(app.has("encyclopedia-detail-back"));

    app.press("nav-profile");
    app.press("profile-tab-roster");
    app.press("roster-character-open-Traveler-Anemo");
    assert!(app.has("profile-character-detail-library-link"));
    app.press("profile-character-detail-library-link");
    assert!(app.has("encyclopedia-detail-characters-aether"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn inventory_import_feeds_growth_gap_and_stays_scoped_to_each_uid() -> Result<(), String> {
    const UID_A: &str = "123450911";
    const UID_B: &str = "123450912";

    let mut app = LayoutHarness::open_prepared(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            db.select_uid(UID_A, true)?;
            db.select_uid(UID_B, true)?;
            crate::growth::seed_weapon_plan_for_test(db, UID_A, "11515", (1, 0), (20, 1))?;
            crate::growth::seed_weapon_plan_for_test(db, UID_B, "11515", (1, 0), (20, 1))?;
            db.select_uid(UID_A, false)?;
            Ok(())
        },
    )?;

    let path_a = app.root.0.join("good-a.json");
    let path_b = app.root.0.join("good-b.json");
    write_good_materials_fixture(&path_a, UID_A, "2026-10-09T08:00:00+08:00", 1_000_000)?;
    write_good_materials_fixture(&path_b, UID_B, "2026-11-09T08:00:00+08:00", 42)?;

    app.press("nav-inventory");
    app.press("inventory-import-toggle");
    app.type_text("inventory-file", &path_a.to_string_lossy());
    app.press("inventory-import-read");
    app.press(&format!("inventory-import-preview-{UID_A}"));
    app.press("inventory-import-confirm");

    app.press("nav-profile");
    app.press("profile-tab-growth");
    app.press("growth-tab-weapon");
    app.press("growth-plan-weapon-growth-11515");
    assert!(
        app.text("growth-stock-captured-at")
            .contains("2026-10-09 08:00")
    );
    let mora = app.text("growth-material-202");
    assert!(mora.contains("库存 1000000"), "{mora}");
    assert!(mora.contains("缺口 0"), "{mora}");

    app.press(&format!("profile-switch-uid-{UID_B}"));
    app.press("nav-inventory");
    app.type_text("inventory-file", &path_b.to_string_lossy());
    app.press("inventory-import-read");
    app.press(&format!("inventory-import-preview-{UID_B}"));
    app.press("inventory-import-confirm");

    app.press("nav-profile");
    app.press("profile-tab-growth");
    app.press("growth-tab-weapon");
    app.press("growth-plan-weapon-growth-11515");
    assert!(
        app.text("growth-stock-captured-at")
            .contains("2026-11-09 08:00")
    );
    let mora = app.text("growth-material-202");
    assert!(mora.contains("库存 42"), "{mora}");
    assert!(mora.contains("缺口 "), "{mora}");
    assert!(!mora.contains("库存 1000000"), "{mora}");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn inventory_miyoushe_sync_requires_the_browsed_uid_and_keeps_equipment_visible()
-> Result<(), String> {
    const UID_A: &str = "100000001";
    const UID_B: &str = "100000002";

    let mut app = LayoutHarness::open_prepared(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            seed_sign_in_account(db)?;
            let inventory = crate::inventory::archive::Inventory {
                weapons: vec![crate::inventory::archive::Weapon {
                    key: "DullBlade".into(),
                    level: 20,
                    ascension: 1,
                    refinement: 1,
                    location: None,
                    lock: Some(false),
                    extra: std::collections::BTreeMap::default(),
                }],
                artifacts: vec![preset_artifact(
                    "GladiatorsFinale",
                    "flower",
                    20,
                    "hp",
                    Some("Traveler"),
                    &[],
                )],
                materials: std::collections::BTreeMap::default(),
            };
            crate::inventory::save_captured_inventory(db, UID_A, &inventory, 1_760_000_000_000)?;
            db.select_uid(UID_B, true)?;
            db.select_uid(UID_A, false)?;
            Ok(())
        },
    )?;

    app.press("nav-inventory");
    app.press("inventory-sync-toggle");
    assert!(app.has("inventory-sync-materials"));
    app.press("inventory-sync-materials");
    for _ in 0..4 {
        app.core.run_component_tasks();
        app.sync();
    }
    let status = app.text("inventory-sync-status");
    assert!(
        status.contains(&format!("已从米游社同步 UID {UID_A} 的 2 种材料")),
        "{status}"
    );
    let backups = backup_paths_from_message(&status);
    assert!(!backups.is_empty() && backups.iter().all(|path| path.is_file()));

    app.press("inventory-category-weapons");
    assert_eq!(app.text("inventory-weapon-title-0"), "无锋剑");
    app.press("inventory-category-artifacts");
    assert!(
        app.text("inventory-artifact-title-0")
            .contains("角斗士的终幕礼")
    );
    app.press("inventory-category-materials");
    assert_eq!(app.text("inventory-material-title-0"), "摩拉");
    assert_eq!(app.text("inventory-material-subtitle-0"), "数量 500");

    app.press("nav-profile");
    app.press(&format!("profile-switch-uid-{UID_B}"));
    app.press("nav-inventory");
    assert!(!app.has("inventory-sync-materials"));
    assert!(app.has("inventory-sync-unavailable"));
    assert!(!app.has("inventory-summary"));
    Ok(())
}

#[test]
fn game_page_never_shows_more_than_one_primary_action() -> Result<(), String> {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &[],
    )?;
    app.press("nav-game");
    let primary_ids = [
        "game-install-primary-primary",
        "game-update-primary-primary",
        "game-verify-primary-primary",
        "game-preload-primary-primary",
    ];
    let visible: Vec<_> = primary_ids
        .into_iter()
        .filter(|test_id| app.has(test_id))
        .collect();
    assert!(
        visible.len() <= 1,
        "游戏管理页同一视口出现多个主按钮：{visible:?}"
    );
    Ok(())
}

#[test]
fn workbench_pages_satisfy_shared_ui_contract() -> Result<(), String> {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &[],
    )?;
    for (nav_id, title, prefix) in [
        ("nav-home", "首页", "home-"),
        ("nav-game", "游戏管理", "game-"),
        ("nav-community", "米游社", "account-"),
        ("nav-profile", "角色资料", "profile-"),
        ("nav-settings", "系统设置", "settings-"),
        ("nav-wishes", "祈愿分析", "wish-"),
        ("nav-inventory", "背包仓库", "inventory-"),
        ("nav-achievements", "成就管理", "achievement-"),
        ("nav-encyclopedia", "游戏资料库", "encyclopedia-"),
        ("nav-plugins", "插件管理", "plugins-"),
    ] {
        app.assert_page_ui_contract(nav_id, title, prefix, PageDataState::Empty);
        if let Some(empty_state) = match nav_id {
            "nav-wishes" => Some("wishes-empty-state"),
            "nav-inventory" => Some("inventory-empty-state"),
            "nav-achievements" => Some("achievements-empty-state"),
            _ => None,
        } {
            assert!(
                app.has(empty_state),
                "{nav_id}: missing page-level empty state {empty_state}"
            );
        }
        if nav_id == "nav-wishes" {
            assert!(
                !app.has("wish-pool-standard")
                    && !app.has("wish-pool-character")
                    && !app.has("wish-pool-weapon")
                    && !app.has("wish-pool-chronicled"),
                "祈愿空态不应渲染 0 抽/0% 的假零卡片"
            );
        }
        if nav_id == "nav-community" {
            assert!(
                !app.has("game-sign-in-card"),
                "未授权空态不应挂载空壳 game-sign-in-card"
            );
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn workbench_pages_satisfy_filled_ui_contract() -> Result<(), String> {
    const UID: &str = "123450541";

    let mut app = LayoutHarness::open_prepared(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            seed_filled_workbench(db)?;
            Ok(())
        },
    )?;

    for (nav_id, title, prefix) in [
        ("nav-home", "首页", "home-"),
        ("nav-game", "游戏管理", "game-"),
        ("nav-community", "米游社", "account-"),
        ("nav-profile", "角色资料", "profile-"),
        ("nav-settings", "系统设置", "settings-"),
        ("nav-wishes", "祈愿分析", "wish-"),
        ("nav-inventory", "背包仓库", "inventory-"),
        ("nav-achievements", "成就管理", "achievement-"),
        ("nav-encyclopedia", "游戏资料库", "encyclopedia-"),
        ("nav-plugins", "插件管理", "plugins-"),
    ] {
        app.assert_page_ui_contract(nav_id, title, prefix, PageDataState::Filled);
        match nav_id {
            "nav-home" => assert!(
                app.text("home-current-uid-value").contains(UID),
                "填充态首页必须显示当前 UID"
            ),
            "nav-community" => {
                assert!(
                    app.has("game-sign-in-card"),
                    "已授权填充态应渲染游戏签到卡片"
                );
                assert!(
                    app.text("account-authorization-card").contains("有效"),
                    "已授权填充态应显示有效授权"
                );
            }
            "nav-profile" => {
                assert_eq!(
                    app.text("profile-active-uid"),
                    format!("当前游戏 UID：{UID}")
                );
                assert!(
                    app.has("roster-character-open-Traveler-Anemo"),
                    "填充态角色资料应挂载捕获到的角色"
                );
            }
            "nav-wishes" => {
                assert!(
                    !app.has("wishes-empty-state") && app.has("wish-pool-character"),
                    "有记录祈愿页不应再显示空态"
                );
            }
            "nav-inventory" => {
                assert!(
                    !app.has("inventory-empty-state") && app.has("inventory-summary"),
                    "有记录背包页不应再显示空态"
                );
            }
            "nav-achievements" => {
                assert!(
                    !app.has("achievements-empty-state") && app.has("achievement-overview"),
                    "有记录成就页不应再显示空态"
                );
            }
            _ => {}
        }
    }
    Ok(())
}

#[test]
fn achievement_row_distinguishes_title_description_and_meta_styles() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["123450541".to_owned()])?;
    app.press("nav-achievements");
    let (&row_id, row_test_id) = app
        .node_test_ids
        .iter()
        .find(|&(&id, test_id)| {
            test_id
                .strip_prefix("achievement-row-")
                .is_some_and(|rest| !rest.starts_with("toggle-"))
                && app.attached.contains(&id)
                && app.is_visible(id)
        })
        .ok_or("missing mounted achievement row")?;

    let mut stack = vec![row_id];
    let mut text_nodes = Vec::new();
    while let Some(node) = stack.pop() {
        for (&child, &parent) in &app.parents {
            if parent == node && app.attached.contains(&child) && app.is_visible(child) {
                if app.kinds.get(&child) == Some(&ViewKind::Text)
                    && let Some(spans) = app.text_spans.get(&child)
                {
                    let label = app.texts.get(&child).cloned().unwrap_or_default();
                    text_nodes.push((label, spans.clone()));
                }
                stack.push(child);
            }
        }
    }

    let (_, title_spans) = text_nodes
        .iter()
        .find(|(_, spans)| {
            spans
                .iter()
                .any(|&(_, size, weight)| (size - 14.0).abs() < 0.1 && weight >= 600)
        })
        .ok_or_else(|| format!("{row_test_id} missing 14px SemiBold title span: {text_nodes:?}"))?;
    let title_style = title_spans[0];
    let has_distinct_secondary = text_nodes.iter().any(|(text, spans)| {
        !text.trim().is_empty()
            && spans
                .iter()
                .any(|&span| span != title_style && (span.1 <= 13.0 || span.2 < title_style.2))
    });
    assert!(
        has_distinct_secondary,
        "{row_test_id}: description/metadata must differ visually from achievement title {text_nodes:?}"
    );
    Ok(())
}

/// Sorts `samples` and reports the least contended and typical sample.
fn perf_summary(samples: &mut [f64]) -> String {
    samples.sort_by(f64::total_cmp);
    format!(
        "min={:.1}ms median={:.1}ms",
        samples.first().copied().unwrap_or_default(),
        samples.get(samples.len() / 2).copied().unwrap_or_default()
    )
}

/// Manual measurement for issue #185, never part of the normal suite:
/// `cargo test -p genshin-go-workbench --lib -- --ignored perf_data_dense`.
///
/// Prints, per data-dense page, the number of mounted list rows (the focus
/// stops a page would hold) and the wall clock of opening it or changing a
/// filter, measured through the `LayoutHarness` rebuild.
#[cfg(target_os = "windows")]
#[test]
#[ignore = "manual performance measurement for issue #185"]
#[expect(
    clippy::too_many_lines,
    reason = "one manual measurement walks every data-dense page it reports"
)]
fn perf_data_dense_pages_report_mounted_lists_and_filter_cost() -> Result<(), String> {
    use std::time::Instant;

    let elapsed = |start: Instant| start.elapsed().as_secs_f64() * 1000.0;
    let timed = |app: &mut LayoutHarness, action: &mut dyn FnMut(&mut LayoutHarness)| {
        let started = Instant::now();
        action(app);
        elapsed(started)
    };

    // 1. Encyclopedia: one 1000+ member collection detail.
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");
    app.type_text("encyclopedia-search", "天地万象");
    let target = app
        .ids
        .keys()
        .find(|id| id.starts_with("encyclopedia-result-achievement"))
        .cloned()
        .ok_or("missing the 天地万象 search hit")?;
    let open_ms = timed(&mut app, &mut |app| app.press(&target));
    eprintln!(
        "METRIC encyclopedia-collection open_ms={open_ms:.1} member_chips={} page_nodes={}",
        app.mounted("encyclopedia-link-achievements-"),
        app.attached.len()
    );
    drop(app);

    // 2. Encyclopedia: expanding a broad search group.
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");
    app.type_text("encyclopedia-search", "的");
    let expand = "encyclopedia-search-expand-characters";
    if app.has(expand) {
        let summary = app.text("encyclopedia-search-summary");
        let expand_ms = timed(&mut app, &mut |app| app.press(expand));
        eprintln!(
            "METRIC encyclopedia-search expand_ms={expand_ms:.1} summary={summary:?} collapsed_rows=8 expanded_rows={}",
            app.mounted("encyclopedia-result-characters-")
        );
    }
    drop(app);

    // 3. Achievements: 75+ collection sidebar and a filter keystroke.
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["100000001".to_owned()])?;
    let open_ms = timed(&mut app, &mut |app| app.press("nav-achievements"));
    let mut filter_ms = Vec::new();
    for query in [
        "探索", "冒险", "挑战", "旅途", "世界", "旅行", "寻找", "收集", "解锁", "完成", "隐藏",
        "宝箱",
    ] {
        filter_ms.push(timed(&mut app, &mut |app| {
            app.type_text("achievement-search", query);
        }));
    }
    eprintln!(
        "METRIC achievements open_ms={open_ms:.1} collection_buttons={} rows={} filter={}",
        app.mounted("achievement-collection-"),
        app.mounted("achievement-row-"),
        perf_summary(&mut filter_ms)
    );
    app.type_text("achievement-search", "");
    let mut page_ms = Vec::new();
    for _ in 0..8 {
        if !app.has("achievement-page-next") {
            break;
        }
        page_ms.push(timed(&mut app, &mut |app| {
            app.press("achievement-page-next");
        }));
    }
    eprintln!(
        "METRIC achievements page_turn={} rows_after={}",
        perf_summary(&mut page_ms),
        app.mounted("achievement-row-")
    );
    drop(app);

    // 4. Wishes: 2000 records, then a 5-star progress list and searches.
    let wishes: Vec<crate::wishes::archive::Wish> =
        serde_json::from_value(serde_json::Value::Array(
            (1..=2000)
                .map(|index| {
                    let rarity = if index % 10 == 0 {
                        "5"
                    } else if index % 3 == 0 {
                        "4"
                    } else {
                        "3"
                    };
                    serde_json::json!({
                        "id": index.to_string(),
                        "time": format!("2025-10-09 {:02}:{:02}:00", index % 24, index % 60),
                        "item_id": if rarity == "5" { "10000003" } else { "11301" },
                        "name": format!("测试{index}"),
                        "gacha_type": "301",
                        "uigf_gacha_type": "301",
                        "rank_type": rarity,
                        "item_type": "角色",
                    })
                })
                .collect(),
        ))
        .map_err(|error| error.to_string())?;
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        let plan = crate::wishes::store::plan("100000001", &wishes, &[]);
        db.write(|tx| crate::wishes::store::insert(tx, &plan))
    })?;
    let open_ms = timed(&mut app, &mut |app| app.press("nav-wishes"));
    let mut filter_ms = Vec::new();
    for index in 1..=12 {
        filter_ms.push(timed(&mut app, &mut |app| {
            app.type_text("wish-search", &format!("测试{index}"));
        }));
    }
    eprintln!(
        "METRIC wishes open_ms={open_ms:.1} progress_rows={} filter={}",
        app.mounted("wish-progress-link-"),
        perf_summary(&mut filter_ms)
    );
    app.type_text("wish-search", "");
    let mut page_ms = Vec::new();
    for _ in 0..8 {
        if !app.has("wish-detail-next") {
            break;
        }
        page_ms.push(timed(&mut app, &mut |app| {
            app.press("wish-detail-next");
        }));
    }
    eprintln!(
        "METRIC wishes page_turn={} rows_after={}",
        perf_summary(&mut page_ms),
        app.mounted("wish-detail-row-")
    );
    drop(app);

    // 5. Inventory: 800 materials, filtered by keystroke.
    let materials = (0..800)
        .map(|index: u32| (format!("TestMaterial{index:03}"), 10 + index))
        .collect();
    let inventory = crate::inventory::archive::Inventory {
        weapons: Vec::new(),
        artifacts: Vec::new(),
        materials,
    };
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        crate::inventory::save_captured_inventory(db, "100000001", &inventory, 1_760_000_000_000)?;
        Ok(())
    })?;
    let open_ms = timed(&mut app, &mut |app| {
        app.press("nav-inventory");
        app.press("inventory-category-materials");
    });
    let mut switch_ms = Vec::new();
    for _ in 0..6 {
        switch_ms.push(timed(&mut app, &mut |app| {
            app.press("inventory-category-weapons");
            app.press("inventory-category-materials");
        }));
    }
    let mut filter_ms = Vec::new();
    for index in 1..=12 {
        filter_ms.push(timed(&mut app, &mut |app| {
            app.type_text("inventory-search", &format!("TestMaterial{index}"));
        }));
    }
    eprintln!(
        "METRIC inventory open_ms={open_ms:.1} switch={} cards={} filter={}",
        perf_summary(&mut switch_ms),
        app.mounted("inventory-material-card-"),
        perf_summary(&mut filter_ms)
    );
    app.type_text("inventory-search", "");
    let mut page_ms = Vec::new();
    for _ in 0..8 {
        if !app.has("inventory-page-next") {
            break;
        }
        page_ms.push(timed(&mut app, &mut |app| {
            app.press("inventory-page-next");
        }));
    }
    eprintln!(
        "METRIC inventory page_turn={} cards_after={}",
        perf_summary(&mut page_ms),
        app.mounted("inventory-material-card-")
    );
    drop(app);

    // 6. Growth: the character picker over the whole catalog.
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &["100000001".to_owned()],
    )?;
    app.press("nav-profile");
    app.press("profile-tab-growth");
    let mut filter_ms = Vec::new();
    for query in [
        "旅行",
        "奇偶",
        "胡桃",
        "钟离",
        "夜兰",
        "甘雨",
        "刻晴",
        "温迪",
        "可莉",
        "迪卢克",
        "琴",
        "莫娜",
    ] {
        filter_ms.push(timed(&mut app, &mut |app| {
            app.type_text("growth-search", query);
        }));
    }
    eprintln!(
        "METRIC growth picker filter={} plans={}",
        perf_summary(&mut filter_ms),
        app.mounted("growth-plan-")
    );
    Ok(())
}
