//! Fixture host for isolated owned-character profile interaction tests.
//!
//! Seeds one UID with a roster, artifact warehouse and wear preset, and
//! supplies a connected in-process proxy so preset editing, wear receipts and
//! confirmation dialogs run end-to-end against the TSX profile page.

use crate::encyclopedia::Encyclopedia;
use crate::launcher::{DesktopHost, NoopMiyoushePort, WorkbenchRuntime};
use crate::profile_fixture_seed::{seed_contract_profile, seed_large_profile, seed_ui_profile};
use crate::settings::Settings;
use genshin_go_core::game_proxy::{
    AGENT_PROTOCOL_VERSION, EquippedSlot, GameProxyPort, GameProxyStatus, ProxyConnection,
    WearCommand, WearReport, WearSlotReport, WearSlotStatus,
    protocol::{Artifact, ArtifactSlot},
};
use genshin_go_core::local_db::{AppDataDir, LocalDb};
use nsh_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
};

const SEED_UID: &str = "123450991";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfileSeedMode {
    Small,
    Contract,
    Large,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfileImageMode {
    Loopback,
    NotFound,
    Offline,
}

thread_local! {
    static FIXTURE_CONFIG: Cell<Option<(ProfileSeedMode, ProfileImageMode)>> = const { Cell::new(None) };
    static FIXTURE_INFO: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Returns the large-fixture card order metadata exposed to TSX layout probes.
pub(crate) fn fixture_info() -> String {
    FIXTURE_INFO.with(|slot| slot.borrow().clone())
}

fn large_fixture_info(
    characters: &[genshin_go_core::roster::Character],
    data: &crate::encyclopedia::Data,
) -> String {
    let mut rows: Vec<(u8, u8, String)> = characters
        .iter()
        .map(|character| {
            let rarity = data
                .by_good_key(&character.key)
                .and_then(|entry| data.rarity(entry))
                .map_or(0, crate::encyclopedia::entities::Rarity::value);
            let test_id = format!(
                "roster-character-open-{}-{}",
                character.key,
                character.element.as_deref().unwrap_or("Cryo")
            );
            (character.level, rarity, test_id)
        })
        .collect();
    rows.sort_by(|left, right| right.0.cmp(&left.0).then(right.1.cmp(&left.1)));
    let cards: Vec<&str> = rows.iter().map(|row| row.2.as_str()).collect();
    let first_four = cards.iter().take(4).copied().collect::<Vec<_>>().join(",");
    let last = cards.last().copied().unwrap_or("");
    format!("count={};firstFour={first_four};last={last}", cards.len())
}

pub(crate) fn configure(seed: ProfileSeedMode, images: ProfileImageMode) {
    FIXTURE_CONFIG.with(|slot| slot.set(Some((seed, images))));
}

pub(crate) fn reset_configuration() {
    FIXTURE_CONFIG.with(|slot| slot.set(None));
}

fn take_configuration() -> (ProfileSeedMode, ProfileImageMode) {
    FIXTURE_CONFIG
        .with(|slot| slot.take())
        .unwrap_or((ProfileSeedMode::Small, ProfileImageMode::Loopback))
}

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

/// Events emitted by the isolated profile fixture host.
#[derive(Debug, Clone, PartialEq, Event)]
pub enum ProfileHostEvent {
    /// The fixture runtime and bridges are installed.
    Ready,
}

/// Isolated fixture host installing a seeded profile and proxy runtime.
#[component]
pub fn ProfileHost(cx: Scope<ProfileHostEvent>) -> impl IntoElement {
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
    let (seed_mode, image_mode) = take_configuration();
    let image_origin = match image_mode {
        ProfileImageMode::Loopback => {
            super::profile_images::reset_requests();
            super::profile_images::set_failed(false);
            super::profile_images::loopback_origin()
        }
        ProfileImageMode::NotFound => {
            super::profile_images::reset_requests();
            super::profile_images::set_failed(true);
            super::profile_images::loopback_origin()
        }
        ProfileImageMode::Offline => {
            super::profile_images::set_failed(false);
            super::profile_images::dead_origin()
        }
    };
    let image_origin = match image_origin {
        Ok(origin) => origin,
        Err(error) => return view().child(text(format!("无法启动图片回环夹具：{error}"))),
    };
    FIXTURE_INFO.with(|slot| *slot.borrow_mut() = String::new());
    let db = LocalDb::open(app_data.clone());
    if let Ok(local_db) = &db {
        let seeded = match seed_mode {
            ProfileSeedMode::Small => seed_ui_profile(local_db, SEED_UID),
            ProfileSeedMode::Contract | ProfileSeedMode::Large => {
                match Encyclopedia::open(&app_data)
                    .and_then(|pack| pack.data().map_err(|error| error.to_string()))
                {
                    Ok(data) if seed_mode == ProfileSeedMode::Contract => {
                        seed_contract_profile(local_db, SEED_UID, &data)
                    }
                    Ok(data) => seed_large_profile(local_db, SEED_UID, &data).map(|summary| {
                        FIXTURE_INFO.with(|slot| {
                            *slot.borrow_mut() = large_fixture_info(&summary.characters, &data);
                        });
                    }),
                    Err(error) => Err(error),
                }
            }
        };
        if let Err(error) = seeded {
            return view().child(text(format!("无法写入角色夹具：{error}")));
        }
    }
    let settings = Settings::open(&app_data.settings_path());
    let runtime = WorkbenchRuntime {
        app_data: Ok(app_data),
        local_db: db,
        miyoushe: Rc::new(NoopMiyoushePort),
        desktop: Some(Rc::new(ProfileDesktop)),
        game_proxy: Rc::new(ProfileProxy::new(SEED_UID)),
        settings,
        #[cfg(target_os = "windows")]
        wish_sync: None,
        image_cache_origin: Some(image_origin),
        bridge_observers: super::bridge_observers(),
    };
    crate::launcher::install_bridge_runtime(runtime);
    effect(move || cx.emit(ProfileHostEvent::Ready));
    view()
}
