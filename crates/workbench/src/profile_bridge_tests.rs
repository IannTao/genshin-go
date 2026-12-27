//! Performance and cache-regression tests for the profile bridge snapshot path.

use super::*;
use crate::encyclopedia::{Data, Encyclopedia, bundled_bytes};
use crate::game_proxy::{
    AGENT_PROTOCOL_VERSION, GameProxyAccess, GameProxyPort, GameProxyStatus, ProxyConnection,
    protocol::{Artifact as AgentArtifact, ArtifactSlot},
};
use crate::inventory::archive::{Artifact, Inventory, Substat, Weapon};
use crate::local_db::TempDb;
use crate::presets::auto_wear::AutoWearSession;
use crate::presets::{PresetDraft, PresetSlotBinding, Slot};
use crate::role_data::RoleDataChanges;
use crate::roster::{Character, Talent};
use nsh_core::element::{Runtime, create_root};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Deref,
    rc::Rc,
    time::{Duration, Instant},
};

const UID_A: &str = "123456789";
const UID_B: &str = "987654321";
const UID_EMPTY: &str = "111222333";
const UID_NO_ROSTER: &str = "444555666";

struct TestPort;

impl GameProxyPort for TestPort {
    fn status(&self) -> GameProxyStatus {
        GameProxyStatus::Disconnected
    }
}

fn fixture_data() -> Result<Data, String> {
    Data::parse(&bundled_bytes()?)
}

fn profile(active_uid: &str) -> Profile {
    Profile {
        uids: vec![active_uid.to_owned()],
        active_uid: Some(active_uid.to_owned()),
        account: None,
    }
}

fn character(guid: &str, key: &str, element: &str) -> Character {
    Character {
        guid: Some(guid.to_owned()),
        config_id: Some("10000002".to_owned()),
        key: key.to_owned(),
        element: Some(element.to_owned()),
        level: 90,
        ascension: 6,
        constellation: 2,
        talent: Talent {
            auto: 9,
            skill: 10,
            burst: 10,
        },
    }
}

fn artifact(
    set_key: &str,
    slot_key: &str,
    main_stat_key: &str,
    location: Option<&str>,
) -> Artifact {
    Artifact {
        set_key: set_key.to_owned(),
        slot_key: slot_key.to_owned(),
        rarity: 5,
        main_stat_key: main_stat_key.to_owned(),
        level: 20,
        substats: vec![Substat {
            key: "critRate_".to_owned(),
            value: 6.6,
            initial_value: Some(3.3),
            rolls: vec![3.3, 3.3],
            extra: BTreeMap::new(),
        }],
        unactivated_substats: Vec::new(),
        location: location.map(str::to_owned),
        lock: Some(true),
        extra: BTreeMap::new(),
    }
}

fn weapon(key: &str, location: &str) -> Weapon {
    Weapon {
        key: key.to_owned(),
        level: 90,
        ascension: 6,
        refinement: 1,
        location: Some(location.to_owned()),
        lock: Some(true),
        extra: BTreeMap::new(),
    }
}

fn sample_inventory(weapon_key: &str, character_key: &str) -> Inventory {
    Inventory {
        weapons: vec![weapon(weapon_key, character_key)],
        artifacts: vec![artifact(
            "GladiatorsFinale",
            "flower",
            "hp",
            Some(character_key),
        )],
        materials: BTreeMap::from([("Mora".to_owned(), 500)]),
    }
}

struct ConnectedPort {
    artifacts: Vec<AgentArtifact>,
}

impl GameProxyPort for ConnectedPort {
    fn status(&self) -> GameProxyStatus {
        GameProxyStatus::Connected(ProxyConnection {
            agent_version: "1.0.0".into(),
            game_build: "5.0.0".into(),
            protocol_version: AGENT_PROTOCOL_VERSION.into(),
        })
    }

    fn active_uid(&self) -> Option<String> {
        Some(UID_A.to_owned())
    }

    fn artifacts(&self) -> Result<Vec<AgentArtifact>, String> {
        Ok(self.artifacts.clone())
    }

    fn scene_id(&self) -> Option<u32> {
        Some(2001)
    }
}

fn with_bridge_harness<T>(
    temp: &TempDb,
    initial: Profile,
    test: impl FnOnce(&ProfileBridge, Signal<Profile>, RoleDataRevisions) -> Result<T, String>,
) -> Result<T, String> {
    with_bridge_harness_port(temp, initial, Rc::new(TestPort), test)
}

fn with_bridge_harness_port<T>(
    temp: &TempDb,
    initial: Profile,
    port: Rc<dyn GameProxyPort>,
    test: impl FnOnce(&ProfileBridge, Signal<Profile>, RoleDataRevisions) -> Result<T, String>,
) -> Result<T, String> {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let database = temp.deref().clone();
    let encyclopedia = Encyclopedia::open(temp.app_data())?;
    let (owner, result) = create_root(move || {
        let proxy = GameProxyAccess::new(port, Rc::new(|| true), Rc::new(|| true));
        let auto_wear = AutoWearSession::for_tests(
            Some(database.clone()),
            proxy.clone(),
            Some(encyclopedia.clone()),
        );
        let profile_signal = signal(initial);
        let revisions = RoleDataRevisions::new();
        let bridge = ProfileBridge::new(
            Ok(database),
            profile_signal,
            None,
            revisions,
            Some(encyclopedia),
            None,
            proxy,
            auto_wear,
        );
        bridge.install();
        let result = test(&bridge, profile_signal, revisions);
        BRIDGE.with(|slot| *slot.borrow_mut() = None);
        result
    });
    owner.dispose();
    result
}

fn changes(roster: bool, growth: bool, inventory: bool) -> RoleDataChanges {
    RoleDataChanges {
        wishes: false,
        achievements: false,
        inventory,
        growth,
        roster,
    }
}

struct LargeFixture {
    characters: Vec<Character>,
    artifacts: usize,
    materials: usize,
}

#[expect(
    clippy::too_many_lines,
    reason = "one fixture seeds the full 90-character, multi-snapshot inventory shape"
)]
fn seed_large_fixture(temp: &TempDb, uid: &str, data: &Data) -> Result<LargeFixture, String> {
    let mut keys = Vec::new();
    let mut seen = BTreeSet::new();
    for row in &data.catalog().characters {
        let key = row.key.as_str().to_owned();
        if key == "Traveler" || !seen.insert(key.clone()) {
            continue;
        }
        if data.by_good_key(&key).is_some() {
            keys.push(key);
        }
        if keys.len() == 90 {
            break;
        }
    }
    if keys.len() != 90 {
        return Err("encyclopedia did not expose 90 distinct characters".to_owned());
    }
    let characters: Vec<Character> = keys
        .iter()
        .enumerate()
        .map(|(index, key)| {
            let mut row = character(&(1000 + index).to_string(), key, "Cryo");
            row.config_id = Some((10_000_000 + index).to_string());
            row
        })
        .collect();
    crate::roster::save_captured(temp, uid, &characters, 1_760_000_000_000, 1_760_000_001_000)?;

    let mut weapons = Vec::new();
    let mut artifacts = Vec::new();
    for row in &characters {
        weapons.push(weapon("DullBlade", &row.key));
        for (slot_key, main_stat_key) in [
            ("flower", "hp"),
            ("plume", "atk"),
            ("sands", "atk_"),
            ("goblet", "pyro_dmg_"),
            ("circlet", "critRate_"),
        ] {
            artifacts.push(Artifact {
                set_key: "GladiatorsFinale".to_owned(),
                slot_key: slot_key.to_owned(),
                rarity: 5,
                main_stat_key: main_stat_key.to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 7.8,
                        initial_value: Some(3.9),
                        rolls: vec![3.9, 3.9],
                        extra: BTreeMap::new(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 14.0,
                        initial_value: Some(7.0),
                        rolls: vec![7.0, 7.0],
                        extra: BTreeMap::new(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: Some(row.key.clone()),
                lock: Some(true),
                extra: BTreeMap::new(),
            });
        }
    }
    for index in 0..400_u32 {
        artifacts.push(Artifact {
            set_key: "GladiatorsFinale".to_owned(),
            slot_key: "flower".to_owned(),
            rarity: 5,
            main_stat_key: "hp".to_owned(),
            level: 20,
            substats: vec![Substat {
                key: "critRate_".to_owned(),
                value: 3.9 * f64::from((index % 5) + 1),
                initial_value: Some(3.9),
                rolls: vec![3.9; usize::try_from((index % 5) + 1).unwrap_or(1)],
                extra: BTreeMap::new(),
            }],
            unactivated_substats: Vec::new(),
            location: None,
            lock: Some(false),
            extra: BTreeMap::new(),
        });
    }
    let materials: BTreeMap<String, u32> = (0_u32..1200)
        .map(|index| (format!("Material{index}"), index + 1))
        .collect();
    let base = Inventory {
        weapons: weapons.clone(),
        artifacts: artifacts.clone(),
        materials: materials.clone(),
    };
    crate::inventory::save_captured_inventory(temp, uid, &base, 1_760_000_000_000)?;

    let first_key = characters[0].key.clone();
    let mut latest_artifacts = artifacts.clone();
    for piece in &mut latest_artifacts {
        if piece.location.as_deref() == Some(first_key.as_str()) {
            "BlizzardStrayer".clone_into(&mut piece.set_key);
        }
    }
    let newer_artifacts = Inventory {
        weapons: Vec::new(),
        artifacts: latest_artifacts,
        materials: BTreeMap::new(),
    };
    crate::inventory::save_captured_inventory(temp, uid, &newer_artifacts, 1_760_000_001_000)?;

    let mut latest_materials = materials;
    latest_materials.insert("SanctifyingElixir".to_owned(), 7);
    latest_materials.insert("DustOfEnlightenment".to_owned(), 3);
    latest_materials.insert("SanctifyingEssence105003".to_owned(), 5);
    latest_materials.insert("SanctifyingUnction".to_owned(), 2);
    let material_only = Inventory {
        weapons: Vec::new(),
        artifacts: Vec::new(),
        materials: latest_materials.clone(),
    };
    crate::inventory::save_captured_inventory(temp, uid, &material_only, 1_760_000_002_000)?;

    let mut latest_weapons = weapons;
    for row in &mut latest_weapons {
        if row.location.as_deref() == Some(first_key.as_str()) {
            "MistsplitterReforged".clone_into(&mut row.key);
            row.refinement = 2;
        }
    }
    let weapon_only = Inventory {
        weapons: latest_weapons,
        artifacts: Vec::new(),
        materials: BTreeMap::new(),
    };
    crate::inventory::save_captured_inventory(temp, uid, &weapon_only, 1_760_000_003_000)?;

    let equipment = crate::inventory::equipment_projection(temp, uid)?;
    let projection = equipment
        .artifacts
        .as_ref()
        .map_err(Clone::clone)?
        .as_ref()
        .ok_or_else(|| "missing artifact projection".to_owned())?;
    let bound = projection
        .for_character(&first_key)
        .iter()
        .find(|row| row.slot_key == "flower")
        .ok_or_else(|| "missing bound artifact".to_owned())?;
    nd_preset(temp, uid, &characters[0], bound)?;

    Ok(LargeFixture {
        characters,
        artifacts: projection.warehouse.len(),
        materials: latest_materials.len(),
    })
}

fn nd_preset(
    temp: &TempDb,
    uid: &str,
    owner: &Character,
    bound: &crate::inventory::EquippedArtifact,
) -> Result<(), String> {
    crate::presets::save_preset(
        temp,
        &PresetDraft {
            uid: uid.to_owned(),
            character_guid: owner.guid.clone().unwrap_or_default(),
            config_id: owner.config_id.clone().unwrap_or_else(|| owner.key.clone()),
            character_name: owner.key.clone(),
            name: "Test Preset".to_owned(),
            slots: vec![PresetSlotBinding {
                slot: Slot::Flower,
                instance_guid: bound.instance_guid.clone(),
                fingerprint: bound.instance_guid.clone(),
                set_key: bound.set_key.clone(),
                rarity: bound.rarity,
                level: bound.level,
                main_stat_key: bound.main_stat_key.clone(),
            }],
        },
    )?;
    Ok(())
}

// Baseline before #316 on this 90-character fixture (debug): about 1.2 s per
// select, 193 SQLite connections, 647 JSON decodes, 90 roster-card projections
// and one planner recompute. The cached path keeps clicks in the low
// millisecond range with at most one presets read and zero inventory decodes.
#[expect(
    clippy::too_many_lines,
    reason = "one regression test measures prime, detail switching and back navigation on the large fixture"
)]
#[test]
fn ninety_character_select_reuses_cached_roster_equipment_and_planner() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-90", &[UID_A])?;
    let data = fixture_data()?;
    let fixture = seed_large_fixture(&temp, UID_A, &data)?;
    let identity0 = fixture.characters[0]
        .guid
        .clone()
        .ok_or_else(|| "missing first guid".to_owned())?;
    let identity1 = fixture.characters[1]
        .guid
        .clone()
        .ok_or_else(|| "missing second guid".to_owned())?;

    with_bridge_harness(&temp, profile(UID_A), |bridge, _profile, _revisions| {
        genshin_go_core::test_metrics::reset();
        perf_metrics::reset();
        let prime_start = Instant::now();
        bridge.prime_cache();
        let prime_elapsed = prime_start.elapsed();
        let prime_store = genshin_go_core::test_metrics::snapshot();
        let prime_bridge = perf_metrics::snapshot();
        assert_eq!(prime_bridge, (1, 1, 90, 0));
        assert_eq!(prime_store.json_decodes, 3);
        assert!(prime_store.connections <= 9, "{prime_store:?}");
        assert!(prime_store.rows < 64, "{prime_store:?}");
        assert!(prime_elapsed < Duration::from_secs(2), "{prime_elapsed:?}");

        let primed = bridge
            .cached_snapshot()
            .ok_or_else(|| "missing primed snapshot".to_owned())?;
        assert_eq!(primed["roster"]["cards"].as_array().map(Vec::len), Some(90));
        assert_eq!(primed["counts"]["presets"], 1);
        assert_eq!(primed["counts"]["growth"], 0);
        let first_card = primed["roster"]["cards"]
            .get(0)
            .ok_or_else(|| "missing first card".to_owned())?;
        assert_eq!(first_card["weapon"]["key"], "MistsplitterReforged");
        assert_eq!(first_card["artifactSet"]["setKey"], "BlizzardStrayer");
        let second_card = primed["roster"]["cards"]
            .get(1)
            .ok_or_else(|| "missing second card".to_owned())?;
        assert_eq!(second_card["weapon"]["key"], "DullBlade");
        assert_eq!(second_card["artifactSet"]["setKey"], "GladiatorsFinale");
        assert_eq!(first_card["icon"]["kind"], "character");
        assert_eq!(first_card["gachaIcon"]["kind"], "gacha");
        assert_eq!(first_card["weapon"]["icon"]["kind"], "weapon");
        assert_eq!(first_card["artifactSet"]["icon"]["kind"], "artifact");

        let mut last = Value::Null;
        for identity in [&identity0, &identity1, &identity0] {
            genshin_go_core::test_metrics::reset();
            perf_metrics::reset();
            let start = Instant::now();
            last = with_bridge(|bridge| {
                *bridge.0.selected.borrow_mut() = Some(identity.clone());
            });
            let elapsed = start.elapsed();
            let store = genshin_go_core::test_metrics::snapshot();
            let counters = perf_metrics::snapshot();
            assert_eq!(counters, (1, 0, 0, 1), "{identity}");
            assert_eq!(last["detail"]["identity"], identity.as_str());
            assert_eq!(store.json_decodes, 0, "{store:?}");
            assert!(store.connections <= 1, "{store:?}");
            assert!(store.rows <= 16, "{store:?}");
            assert!(elapsed < Duration::from_millis(150), "{elapsed:?}");
        }

        assert!(
            last["detail"]["name"]
                .as_str()
                .is_some_and(|name| !name.is_empty())
        );
        assert_eq!(last["detail"]["weapon"]["key"], "MistsplitterReforged");
        assert_eq!(last["detail"]["weapon"]["icon"]["kind"], "weapon");
        assert_eq!(
            last["detail"]["weapon"]["iconTestId"],
            "profile-character-detail-weapon-icon"
        );
        assert_eq!(last["detail"]["icon"]["kind"], "character");
        assert_eq!(last["detail"]["gachaIcon"]["kind"], "gacha");
        assert_eq!(
            last["detail"]["talents"]["combat"].as_array().map(Vec::len),
            Some(3)
        );
        assert_eq!(
            last["detail"]["talents"]["combat"][0]["icon"]["kind"],
            "skill"
        );
        assert_eq!(last["detail"]["artifacts"]["count"], 5);
        assert_eq!(last["detail"]["artifacts"]["hasSnapshot"], true);
        assert_eq!(
            last["detail"]["artifacts"]["slots"][0]["setKey"],
            "BlizzardStrayer"
        );
        assert_eq!(
            last["detail"]["artifacts"]["slots"][0]["icon"]["kind"],
            "artifact"
        );
        assert_eq!(
            last["detail"]["artifacts"]["slots"][0]["substats"][0]["rolls"],
            2
        );
        assert_eq!(
            last["detail"]["stats"]["rows"].as_array().map(Vec::len),
            Some(6)
        );
        assert_eq!(
            last["detail"]["presets"]["cards"].as_array().map(Vec::len),
            Some(1)
        );
        let preset_slots = last["detail"]["presets"]["cards"][0]["slots"]
            .as_str()
            .ok_or_else(|| "missing preset slot summary".to_owned())?;
        assert!(!preset_slots.contains("缺失"), "{preset_slots}");
        assert_eq!(
            last["planner"]["resource"]["elixirInventoryQuantity"],
            json!(7)
        );
        assert_eq!(
            last["planner"]["resource"]["dustInventoryQuantity"],
            json!(3)
        );
        assert_eq!(last["planner"]["uid"], UID_A);

        genshin_go_core::test_metrics::reset();
        perf_metrics::reset();
        let back_start = Instant::now();
        let back = with_bridge(|bridge| {
            *bridge.0.selected.borrow_mut() = None;
        });
        let back_elapsed = back_start.elapsed();
        let back_store = genshin_go_core::test_metrics::snapshot();
        assert_eq!(perf_metrics::snapshot(), (1, 0, 0, 0));
        assert!(back["detail"].is_null());
        assert_eq!(back_store.connections, 0);
        assert_eq!(back_store.json_decodes, 0);
        assert_eq!(back_store.rows, 0);
        assert!(
            back_elapsed < Duration::from_millis(150),
            "{back_elapsed:?}"
        );
        assert!(fixture.artifacts >= 800);
        assert!(fixture.materials >= 1200);
        Ok(())
    })
}

#[test]
fn roster_and_inventory_cache_expire_on_domain_revisions() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-revisions", &[UID_A])?;
    let ayaka = character("1001", "KamisatoAyaka", "Cryo");
    crate::roster::save_captured(
        &temp,
        UID_A,
        std::slice::from_ref(&ayaka),
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    crate::inventory::save_captured_inventory(
        &temp,
        UID_A,
        &sample_inventory("MistsplitterReforged", "KamisatoAyaka"),
        1_760_000_000_000,
    )?;

    with_bridge_harness(&temp, profile(UID_A), |bridge, _profile, revisions| {
        genshin_go_core::test_metrics::reset();
        perf_metrics::reset();
        bridge.prime_cache();
        assert_eq!(perf_metrics::snapshot(), (1, 1, 1, 0));

        let selected = with_bridge(|bridge| {
            *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
        });
        assert_eq!(selected["detail"]["weapon"]["key"], "MistsplitterReforged");

        let updated_roster = vec![ayaka.clone(), character("1002", "Amber", "Pyro")];
        crate::roster::save_captured(
            &temp,
            UID_A,
            &updated_roster,
            1_760_000_001_000,
            1_760_000_001_100,
        )?
        .ok_or_else(|| "roster update was rejected".to_owned())?;
        revisions.notify(changes(true, false, false));
        genshin_go_core::test_metrics::reset();
        perf_metrics::reset();
        let snapshot = bridge.snapshot();
        let store = genshin_go_core::test_metrics::snapshot();
        assert_eq!(perf_metrics::snapshot(), (1, 1, 2, 1));
        assert_eq!(
            snapshot["roster"]["cards"].as_array().map(Vec::len),
            Some(2)
        );
        assert_eq!(snapshot["detail"]["identity"], "1001");
        assert_eq!(store.json_decodes, 1, "{store:?}");

        crate::inventory::save_captured_inventory(
            &temp,
            UID_A,
            &sample_inventory("StaffOfHoma", "KamisatoAyaka"),
            1_760_000_002_000,
        )?;
        revisions.notify(changes(false, false, true));
        genshin_go_core::test_metrics::reset();
        perf_metrics::reset();
        let snapshot = bridge.snapshot();
        let store = genshin_go_core::test_metrics::snapshot();
        assert_eq!(perf_metrics::snapshot(), (1, 1, 2, 1));
        assert_eq!(snapshot["detail"]["weapon"]["key"], "StaffOfHoma");
        assert_eq!(
            snapshot["roster"]["cards"][0]["weapon"]["key"],
            "StaffOfHoma"
        );
        assert_eq!(store.json_decodes, 2, "{store:?}");

        genshin_go_core::test_metrics::reset();
        perf_metrics::reset();
        let _ = with_bridge(|bridge| bridge.open_create("1001", "KamisatoAyaka"));
        assert_eq!(perf_metrics::snapshot().0, 1);
        Ok(())
    })
}

#[test]
fn uid_switch_clears_selected_and_reloads_caches() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-uid-switch", &[UID_A, UID_B])?;
    crate::roster::save_captured(
        &temp,
        UID_A,
        &[character("1001", "KamisatoAyaka", "Cryo")],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    crate::roster::save_captured(
        &temp,
        UID_B,
        &[character("2001", "HuTao", "Pyro")],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    crate::inventory::save_captured_inventory(
        &temp,
        UID_A,
        &sample_inventory("MistsplitterReforged", "KamisatoAyaka"),
        1_760_000_000_000,
    )?;
    crate::inventory::save_captured_inventory(
        &temp,
        UID_B,
        &sample_inventory("StaffOfHoma", "HuTao"),
        1_760_000_000_000,
    )?;
    let mut initial = profile(UID_A);
    initial.uids = vec![UID_A.to_owned(), UID_B.to_owned()];

    with_bridge_harness(&temp, initial, |bridge, profile_signal, _revisions| {
        bridge.prime_cache();
        let selected = with_bridge(|bridge| {
            *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
        });
        assert_eq!(selected["detail"]["identity"], "1001");

        profile_signal.update(|profile| {
            profile.active_uid = Some(UID_B.to_owned());
        });
        genshin_go_core::test_metrics::reset();
        perf_metrics::reset();
        let switched = bridge.snapshot();
        let store = genshin_go_core::test_metrics::snapshot();
        assert_eq!(switched["activeUid"], UID_B);
        assert!(switched["detail"].is_null());
        assert_eq!(switched["roster"]["cards"][0]["identity"], "2001");
        assert_eq!(
            switched["roster"]["cards"][0]["weapon"]["key"],
            "StaffOfHoma"
        );
        assert_eq!(perf_metrics::snapshot(), (1, 1, 1, 0));
        assert_eq!(store.json_decodes, 3, "{store:?}");

        genshin_go_core::test_metrics::reset();
        perf_metrics::reset();
        let detail = with_bridge(|bridge| {
            *bridge.0.selected.borrow_mut() = Some("2001".to_owned());
        });
        let store = genshin_go_core::test_metrics::snapshot();
        assert_eq!(detail["detail"]["identity"], "2001");
        assert_eq!(detail["detail"]["weapon"]["key"], "StaffOfHoma");
        assert_eq!(perf_metrics::snapshot(), (1, 0, 0, 1));
        assert_eq!(store.json_decodes, 0, "{store:?}");
        Ok(())
    })
}

#[test]
fn empty_inventory_empty_roster_and_no_uid_project_safely() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-empty", &[UID_EMPTY, UID_NO_ROSTER])?;
    crate::roster::save_captured(
        &temp,
        UID_EMPTY,
        &[character("1001", "KamisatoAyaka", "Cryo")],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    let mut initial = profile(UID_EMPTY);
    initial.uids = vec![UID_EMPTY.to_owned(), UID_NO_ROSTER.to_owned()];

    with_bridge_harness(&temp, initial, |bridge, profile_signal, _revisions| {
        genshin_go_core::test_metrics::reset();
        perf_metrics::reset();
        bridge.prime_cache();
        let primed = bridge
            .cached_snapshot()
            .ok_or_else(|| "missing primed snapshot".to_owned())?;
        assert_eq!(primed["roster"]["state"], "list");
        assert_eq!(primed["roster"]["cards"][0]["weapon"], Value::Null);
        assert_eq!(primed["roster"]["cards"][0]["artifactSet"], Value::Null);
        assert_eq!(primed["planner"]["state"], "noSnapshot");
        let prime_store = genshin_go_core::test_metrics::snapshot();
        assert_eq!(prime_store.json_decodes, 1, "{prime_store:?}");

        genshin_go_core::test_metrics::reset();
        perf_metrics::reset();
        let detail = with_bridge(|bridge| {
            *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
        });
        let store = genshin_go_core::test_metrics::snapshot();
        assert_eq!(detail["detail"]["identity"], "1001");
        assert_eq!(detail["detail"]["weapon"]["equipped"], false);
        assert_eq!(detail["detail"]["artifacts"]["hasSnapshot"], false);
        assert_eq!(detail["detail"]["artifacts"]["count"], 0);
        assert_eq!(detail["detail"]["presets"]["cards"], json!([]));
        assert_eq!(perf_metrics::snapshot(), (1, 0, 0, 1));
        assert_eq!(store.json_decodes, 0, "{store:?}");
        assert!(store.connections <= 1, "{store:?}");

        profile_signal.update(|profile| {
            profile.active_uid = Some(UID_NO_ROSTER.to_owned());
        });
        let empty = bridge.snapshot();
        assert_eq!(empty["activeUid"], UID_NO_ROSTER);
        assert_eq!(empty["roster"]["state"], "empty");
        assert_eq!(empty["roster"]["cards"], json!([]));
        assert!(empty["detail"].is_null());
        let missing = with_bridge(|bridge| {
            *bridge.0.selected.borrow_mut() = Some("9999".to_owned());
        });
        assert!(missing["detail"].is_null());

        profile_signal.update(|profile| {
            profile.active_uid = None;
        });
        let no_uid = bridge.snapshot();
        assert_eq!(no_uid["activeUid"], Value::Null);
        assert_eq!(no_uid["roster"]["state"], "noUid");
        assert_eq!(no_uid["planner"]["state"], "noUid");
        assert!(no_uid["detail"].is_null());
        Ok(())
    })
}

#[test]
fn growth_dashboard_reuses_revision_cache_and_invalidates_on_mutation() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-growth", &[UID_A])?;
    crate::roster::save_captured(
        &temp,
        UID_A,
        &[character("1001", "KamisatoAyaka", "Cryo")],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    let inventory = Inventory {
        weapons: vec![weapon("MistsplitterReforged", "KamisatoAyaka")],
        artifacts: vec![artifact(
            "BlizzardStrayer",
            "flower",
            "hp",
            Some("KamisatoAyaka"),
        )],
        materials: (0_u32..300)
            .map(|index| (format!("Material{index}"), index + 1))
            .collect(),
    };
    crate::inventory::save_captured_inventory(&temp, UID_A, &inventory, 1_760_000_000_000)?;

    with_bridge_harness(&temp, profile(UID_A), |bridge, _profile, revisions| {
        genshin_go_core::test_metrics::reset();
        let first = NativeProfile::growth_dashboard(UID_A.to_owned());
        assert_eq!(first["ok"], true);
        let first_store = genshin_go_core::test_metrics::snapshot();
        assert!(first_store.connections > 0, "{first_store:?}");
        assert!(first_store.rows >= 300, "{first_store:?}");

        genshin_go_core::test_metrics::reset();
        let second = NativeProfile::growth_dashboard(UID_A.to_owned());
        assert_eq!(first, second);
        let hit_store = genshin_go_core::test_metrics::snapshot();
        assert_eq!(hit_store.connections, 0);
        assert_eq!(hit_store.rows, 0);
        assert_eq!(hit_store.json_decodes, 0);

        let _ = NativeProfile::growth_delete(
            "character".to_owned(),
            "missing".to_owned(),
            UID_A.to_owned(),
        );
        genshin_go_core::test_metrics::reset();
        let _ = NativeProfile::growth_dashboard(UID_A.to_owned());
        assert!(genshin_go_core::test_metrics::snapshot().connections > 0);

        revisions.notify(changes(false, true, false));
        genshin_go_core::test_metrics::reset();
        let _ = NativeProfile::growth_dashboard(UID_A.to_owned());
        assert!(genshin_go_core::test_metrics::snapshot().connections > 0);
        let _ = bridge;
        Ok(())
    })
}

fn board_characters() -> Vec<Character> {
    let mut traveler = character("1001", "Traveler", "Anemo");
    traveler.config_id = Some("10000005".to_owned());
    let mut amber = character("1002", "Amber", "Pyro");
    amber.config_id = Some("10000021".to_owned());
    vec![traveler, amber]
}

fn binding_with(slot: Slot, guid: &str, set_key: &str, main_stat_key: &str) -> PresetSlotBinding {
    PresetSlotBinding {
        slot,
        instance_guid: guid.to_owned(),
        fingerprint: guid.to_owned(),
        set_key: set_key.to_owned(),
        rarity: 5,
        level: 20,
        main_stat_key: main_stat_key.to_owned(),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one projection contract keeps slot statuses, editor defaults, picker rows and automation copy together"
)]
#[test]
fn preset_checklist_and_editor_project_statuses_owner_main_stat_and_automation()
-> Result<(), String> {
    let temp = TempDb::with_uids("profile-preset-board", &[UID_A])?;
    let characters = board_characters();
    crate::roster::save_captured(
        &temp,
        UID_A,
        &characters,
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    let inventory = Inventory {
        weapons: vec![weapon("DullBlade", "Traveler")],
        artifacts: vec![
            artifact("GladiatorsFinale", "flower", "hp", Some("Traveler")),
            artifact("GladiatorsFinale", "plume", "atk", Some("Amber")),
            artifact("GladiatorsFinale", "sands", "atk_", Some("Traveler")),
            artifact("GladiatorsFinale", "goblet", "pyro_dmg_", None),
        ],
        materials: BTreeMap::new(),
    };
    crate::inventory::save_captured_inventory(&temp, UID_A, &inventory, 1_760_000_000_000)?;
    let projection = crate::inventory::equipment_projection(&temp, UID_A)?;
    let artifacts = projection
        .artifacts
        .as_ref()
        .map_err(Clone::clone)?
        .as_ref()
        .ok_or_else(|| "missing artifact projection".to_owned())?
        .warehouse
        .clone();
    let warehouse_guid = |slot_key: &str| -> Result<String, String> {
        artifacts
            .iter()
            .find(|artifact| artifact.slot_key == slot_key)
            .map(|artifact| artifact.instance_guid.clone())
            .ok_or_else(|| format!("missing warehouse artifact for {slot_key}"))
    };
    let preset_id = crate::presets::save_preset(
        &temp,
        &PresetDraft {
            uid: UID_A.to_owned(),
            character_guid: "1001".to_owned(),
            config_id: "10000005".to_owned(),
            character_name: "Traveler".to_owned(),
            name: "棋盘预设".to_owned(),
            slots: vec![
                binding_with(
                    Slot::Flower,
                    &warehouse_guid("flower")?,
                    "GladiatorsFinale",
                    "hp",
                ),
                binding_with(
                    Slot::Plume,
                    &warehouse_guid("plume")?,
                    "GladiatorsFinale",
                    "atk",
                ),
                binding_with(
                    Slot::Sands,
                    &warehouse_guid("sands")?,
                    "GladiatorsFinale",
                    "hp",
                ),
                binding_with(Slot::Goblet, "missing-instance", "GladiatorsFinale", "hp"),
            ],
        },
    )?;
    crate::presets::save_automation(
        &temp,
        UID_A,
        preset_id,
        &crate::presets::Automation {
            enabled: true,
            scene_ids: vec!["2001".to_owned()],
            team_members: vec!["1002".to_owned()],
        },
    )?;

    with_bridge_harness(&temp, profile(UID_A), |bridge, _profile, _revisions| {
        bridge.prime_cache();
        let snapshot = with_bridge(|bridge| {
            *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
        });
        let card = &snapshot["detail"]["presets"]["cards"][0];
        assert_eq!(card["characterIdentity"], "1001");
        assert_eq!(card["characterKey"], "Traveler");
        assert_eq!(card["characterName"], "旅行者");
        assert_eq!(card["characterIcon"]["kind"], "gacha");
        assert!(
            card["setSummary"]
                .as_str()
                .is_some_and(|text| text.contains("4 件"))
        );
        assert_eq!(card["wearLabel"], "一键穿戴");
        assert_eq!(card["editLabel"], "编辑预设");
        assert_eq!(card["deleteLabel"], "删除");
        let rows = card["slotRows"]
            .as_array()
            .ok_or_else(|| "missing slot rows".to_owned())?;
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0]["slotKey"], "flower");
        assert_eq!(rows[0]["statusKey"], "ready");
        assert_eq!(rows[0]["statusTone"], "positive");
        assert_eq!(rows[0]["owner"], "旅行者");
        assert_eq!(rows[0]["mainStatLabel"], "生命值");
        assert_eq!(rows[0]["levelLabel"], "+20");
        assert_eq!(rows[0]["icon"]["kind"], "artifact");
        assert_eq!(rows[1]["statusKey"], "borrow");
        assert_eq!(rows[1]["statusLabel"], "从安柏转移");
        assert_eq!(rows[1]["owner"], "安柏");
        assert_eq!(rows[2]["statusKey"], "mismatch");
        assert_eq!(rows[2]["statusLabel"], "指纹不符");
        assert_eq!(rows[3]["statusKey"], "missing");
        assert_eq!(rows[3]["statusLabel"], "实例缺失");
        assert_eq!(rows[3]["owner"], "缺失");
        assert_eq!(rows[4]["statusKey"], "empty");
        assert_eq!(rows[4]["statusLabel"], "空位保留");
        assert_eq!(rows[4]["mainStatLabel"], "—");
        assert!(rows[4]["level"].is_null());
        assert_eq!(card["automation"]["statusLabel"], "已开启");
        assert_eq!(
            card["automation"]["summaryText"],
            "场景：2001 · 队伍：旅行者 + 安柏"
        );
        assert_eq!(card["automation"]["globalHint"], "等待首页全局总开关开启");
        assert_eq!(card["automation"]["enabledLabel"], "已开启");

        let created = with_bridge(|bridge| {
            bridge.open_create("1001", "Traveler");
        });
        let editor = &created["detail"]["presets"]["editor"];
        assert_eq!(editor["title"], "新建圣遗物预设 · 旅行者");
        assert_eq!(editor["characterName"], "旅行者");
        assert_eq!(editor["characterIcon"]["kind"], "gacha");
        assert_eq!(editor["activeSlotKey"], "flower");
        assert_eq!(editor["activeSlotLabel"], "生之花");
        assert_eq!(editor["slots"][0]["active"], true);
        assert_eq!(editor["slots"][0]["summary"], "生之花 · 空位");
        assert_eq!(editor["slots"][0]["selected"], "未绑定圣遗物");
        assert_eq!(editor["picker"]["title"], "仓库候选：生之花");
        let picker_rows = editor["picker"]["artifacts"]
            .as_array()
            .ok_or_else(|| "missing picker artifacts".to_owned())?;
        assert_eq!(picker_rows.len(), 1);
        assert_eq!(picker_rows[0]["icon"]["kind"], "artifact");
        assert!(
            picker_rows[0]["substatsLabel"]
                .as_str()
                .is_some_and(|text| text.starts_with("副词条："))
        );

        let preset = crate::presets::read_preset(&temp, UID_A, preset_id)?
            .ok_or_else(|| "missing saved preset".to_owned())?;
        let edited = with_bridge(|bridge| {
            bridge.open_edit(&preset, "Traveler");
        });
        let editor = &edited["detail"]["presets"]["editor"];
        assert_eq!(editor["title"], "编辑圣遗物预设 · 旅行者");
        assert!(
            editor["slots"][0]["summary"]
                .as_str()
                .is_some_and(|text| text.starts_with("生之花 · "))
        );
        assert!(
            editor["slots"][0]["selected"]
                .as_str()
                .is_some_and(|text| text.ends_with("归属：旅行者"))
        );
        assert_eq!(editor["slots"][4]["selected"], "未绑定圣遗物");
        Ok(())
    })
}

#[test]
fn preset_checklist_uses_agent_artifacts_for_borrow_ready_mismatch_and_missing()
-> Result<(), String> {
    let temp = TempDb::with_uids("profile-preset-agent-board", &[UID_A])?;
    let characters = board_characters();
    crate::roster::save_captured(
        &temp,
        UID_A,
        &characters,
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    let preset_id = crate::presets::save_preset(
        &temp,
        &PresetDraft {
            uid: UID_A.to_owned(),
            character_guid: "1001".to_owned(),
            config_id: "10000005".to_owned(),
            character_name: "Traveler".to_owned(),
            name: "代理校验".to_owned(),
            slots: vec![
                binding_with(Slot::Flower, "7001", "GladiatorsFinale", "hp"),
                binding_with(Slot::Plume, "7005", "GladiatorsFinale", "atk"),
                binding_with(Slot::Sands, "7002", "GladiatorsFinale", "atk_"),
                binding_with(Slot::Goblet, "7003", "GladiatorsFinale", "hp"),
                binding_with(Slot::Circlet, "7004", "GladiatorsFinale", "critDMG_"),
            ],
        },
    )?;
    let artifacts = vec![
        agent_artifact(7001, ArtifactSlot::Flower, "7001", Some(1002)),
        agent_artifact(7005, ArtifactSlot::Plume, "7005", None),
        agent_artifact(7003, ArtifactSlot::Goblet, "changed", None),
        agent_artifact(7004, ArtifactSlot::Circlet, "7004", None),
    ];
    with_bridge_harness_port(
        &temp,
        profile(UID_A),
        Rc::new(ConnectedPort { artifacts }),
        |bridge, _profile, _revisions| {
            bridge.prime_cache();
            let snapshot = with_bridge(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
            });
            let card = &snapshot["detail"]["presets"]["cards"][0];
            assert_eq!(card["id"], json!(preset_id));
            let rows = card["slotRows"]
                .as_array()
                .ok_or_else(|| "missing slot rows".to_owned())?;
            assert_eq!(rows[0]["statusKey"], "borrow");
            assert_eq!(rows[0]["statusLabel"], "从安柏转移");
            assert_eq!(rows[0]["owner"], "安柏");
            assert_eq!(rows[1]["statusKey"], "ready");
            assert_eq!(rows[1]["owner"], "未装备");
            assert_eq!(rows[2]["statusKey"], "missing");
            assert_eq!(rows[2]["statusLabel"], "实例缺失");
            assert_eq!(rows[3]["statusKey"], "mismatch");
            assert_eq!(rows[3]["statusLabel"], "指纹不符");
            assert_eq!(rows[4]["statusKey"], "ready");
            Ok(())
        },
    )
}

fn agent_artifact(
    guid: u64,
    slot: ArtifactSlot,
    fingerprint: &str,
    equipped_by: Option<u64>,
) -> AgentArtifact {
    AgentArtifact {
        guid,
        config_id: 2000,
        set_id: 150,
        slot,
        level: 20,
        rarity: 5,
        main_stat: "hp".to_owned(),
        sub_stats: Vec::new(),
        equipped_by,
        locked: false,
        fingerprint: fingerprint.to_owned(),
    }
}
