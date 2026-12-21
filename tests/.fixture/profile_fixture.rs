//! TSX shell host for isolated owned-character profile interaction tests.
//!
//! Seeds one UID with a roster, artifact warehouse and wear preset, and
//! supplies a connected in-process proxy so preset editing, wear receipts and
//! confirmation dialogs run end-to-end against the TSX profile page.

use genshin_go_workbench::game_proxy::{
    AGENT_PROTOCOL_VERSION, EquippedSlot, GameProxyPort, GameProxyStatus, ProxyConnection,
    WearCommand, WearReport, WearSlotReport, WearSlotStatus,
    protocol::{Artifact, ArtifactSlot},
};
use genshin_go_workbench::launcher::{
    DesktopHost, NoopMiyoushePort, WorkbenchRuntime, install_fixture_runtime,
};
use genshin_go_workbench::local_db::{AppDataDir, LocalDb};
use genshin_go_workbench::settings::Settings;
use nsh_core::prelude::*;
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
};

const SEED_UID: &str = "123450991";

struct ProfileDesktop;

impl DesktopHost for ProfileDesktop {}

struct ProfileProxy {
    status: GameProxyStatus,
    active_uid: Option<String>,
    equipment: RefCell<HashMap<u64, Vec<EquippedSlot>>>,
}

impl ProfileProxy {
    fn new(uid: &str) -> Self {
        let mut equipment = HashMap::new();
        equipment.insert(
            1002,
            vec![EquippedSlot {
                slot: ArtifactSlot::Flower,
                artifact_guid: 7001,
            }],
        );
        Self {
            status: GameProxyStatus::Connected(ProxyConnection {
                agent_version: "1.0.0".into(),
                game_build: "5.0.0".into(),
                protocol_version: AGENT_PROTOCOL_VERSION.into(),
            }),
            active_uid: Some(uid.to_owned()),
            equipment: RefCell::new(equipment),
        }
    }
}

impl GameProxyPort for ProfileProxy {
    fn status(&self) -> GameProxyStatus {
        self.status.clone()
    }

    fn active_uid(&self) -> Option<String> {
        self.active_uid.clone()
    }

    fn artifacts(&self) -> Result<Vec<Artifact>, String> {
        Ok([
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
        .collect())
    }

    fn wear(&self, command: WearCommand) -> Result<WearReport, String> {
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
            .or_insert_with(Vec::new);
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
        Ok(self
            .equipment
            .borrow()
            .get(&character_guid)
            .cloned()
            .unwrap_or_default())
    }

    fn scene_id(&self) -> Option<u32> {
        Some(2001)
    }
}

fn fixture_root() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("genshin-go-profile-fixture-{}-{seq}", std::process::id());
    if let Some(base) = std::env::var_os("GENSHIN_GO_DATA_DIR") {
        let base = PathBuf::from(base);
        if base.is_absolute() {
            return base.join(name);
        }
    }
    std::env::temp_dir().join(name)
}

/// Props of the isolated TSX profile fixture host.
#[derive(Clone, PartialEq, Props)]
pub struct ProfileHostProps {
    /// The TSX application shell rendered over the fixture runtime.
    pub children: Prop<Children>,
}

/// Isolated fixture host rendering the TSX shell with a seeded profile and proxy.
#[component]
pub fn ProfileHost(props: ProfileHostProps) -> impl IntoElement {
    let app_data = match AppDataDir::new(fixture_root()) {
        Ok(app_data) => app_data,
        Err(error) => return view().child(text(format!("无法初始化测试数据目录：{error}"))),
    };
    if let Err(error) = std::fs::create_dir_all(app_data.root()).and_then(|()| {
        std::fs::write(
            app_data.legacy_plugin_state_path(),
            r#"{"version":1,"injection_enabled":true,"plugins":{}}"#,
        )
    }) {
        return view().child(text(format!("无法写入插件开关夹具：{error}")));
    }
    let db = LocalDb::open(app_data.clone());
    if let Ok(local_db) = &db
        && let Err(error) =
            genshin_go_workbench::profile_fixture_seed::seed_ui_profile(local_db, SEED_UID)
    {
        return view().child(text(format!("无法写入角色夹具：{error}")));
    }
    let settings = Settings::open(&app_data.settings_path());
    let runtime = WorkbenchRuntime {
        app_data: Ok(app_data),
        local_db: db,
        miyoushe: Rc::new(NoopMiyoushePort),
        desktop: Some(Rc::new(ProfileDesktop)),
        game_proxy: Rc::new(ProfileProxy::new(SEED_UID)),
        settings,
    };
    install_fixture_runtime(runtime);
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(props.children)
}
