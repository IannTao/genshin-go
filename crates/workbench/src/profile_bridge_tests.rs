//! Cache, revision-matrix and cross-interface tests for the profile domain.
//!
//! Assertions use observable projection changes and `genshin_go_core::test_metrics`
//! SQLite counters instead of removed in-bridge performance counters.

use super::*;
use crate::encyclopedia::{Data, Encyclopedia, bundled_bytes};
use crate::growth::bridge::NativeGrowth;
use crate::image_cache::ImageCache;
use crate::inventory::analysis::{
    ArtifactAnalysis, CachedAnalysis, CachedEnhancement, EnhanceCache, TriageCache,
};
use crate::inventory::archive::{Artifact, Inventory, Substat, Weapon};
use crate::presets::auto_wear::AutoWearSession;
use crate::presets::{PresetDraft, PresetSlotBinding, Slot};
use crate::profile::cache::{CacheFamily, CacheStats};
use crate::role_data::{DataRevision, RoleDataChanges, RoleDataRevisions};
use genshin_go_core::game_proxy::{
    AGENT_PROTOCOL_VERSION, GameProxyAccess, GameProxyPort, GameProxyStatus, ProxyConnection,
    protocol::{Artifact as AgentArtifact, ArtifactSlot},
};
use genshin_go_core::local_db::TempDb;
use genshin_go_core::roster::{Character, Talent};
use nsh_core::element::{Runtime, create_root};
use serde_json::json;

fn json_value<T: nsh_core::element::JsValue>(value: &T) -> Value {
    nsh_core::element::to_json(value).unwrap_or(Value::Null)
}

fn with_bridge_json(change: impl FnOnce(&ProfileBridge)) -> Value {
    json_value(&with_bridge(change))
}

fn growth_dashboard(uid: &str) -> Value {
    json_value(&NativeGrowth::dashboard(uid.to_owned()))
}
use std::{collections::BTreeMap, ops::Deref, path::PathBuf, rc::Rc, sync::Arc};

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
    test: impl FnOnce(
        &ProfileBridge,
        Signal<Profile>,
        RoleDataRevisions,
        Encyclopedia,
    ) -> Result<T, String>,
) -> Result<T, String> {
    with_bridge_harness_port(temp, initial, Rc::new(TestPort), test)
}

fn with_bridge_harness_port<T>(
    temp: &TempDb,
    initial: Profile,
    port: Rc<dyn GameProxyPort>,
    test: impl FnOnce(
        &ProfileBridge,
        Signal<Profile>,
        RoleDataRevisions,
        Encyclopedia,
    ) -> Result<T, String>,
) -> Result<T, String> {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let database = temp.deref().clone();
    let encyclopedia = Encyclopedia::open(temp.app_data())?;
    let test_encyclopedia = encyclopedia.clone();
    let (owner, result) = create_root(move || {
        let proxy = GameProxyAccess::new(port, Rc::new(|| true), Rc::new(|| true));
        let revisions = RoleDataRevisions::new();
        let auto_wear = AutoWearSession::for_tests(
            Some(database.clone()),
            proxy.clone(),
            Some(encyclopedia.clone()),
            revisions,
        );
        let profile_signal = signal(initial);
        let bridge = ProfileBridge::new(
            Ok(database),
            profile_signal,
            None,
            revisions,
            Some(encyclopedia),
            proxy,
            auto_wear,
        );
        bridge.install();
        test(&bridge, profile_signal, revisions, test_encyclopedia)
    });
    owner.dispose();
    result
}

fn changes(roster: bool, growth: bool, inventory: bool) -> RoleDataChanges {
    RoleDataChanges {
        inventory,
        growth,
        roster,
        ..RoleDataChanges::none()
    }
}

fn reset_store_metrics() {
    genshin_go_core::test_metrics::reset();
}

fn store_connection_count() -> u64 {
    genshin_go_core::test_metrics::snapshot().connections
}

fn assert_cache_usage(stats: &CacheStats, family: CacheFamily, hits: u64, misses: u64) {
    assert_eq!(stats.hits(family), hits, "{family:?} hits in {stats:?}");
    assert_eq!(
        stats.misses(family),
        misses,
        "{family:?} misses in {stats:?}"
    );
}

fn seed_large_fixture(
    temp: &TempDb,
    uid: &str,
    data: &Data,
) -> Result<crate::profile_fixture_seed::LargeFixtureSummary, String> {
    crate::profile_fixture_seed::seed_large_profile(temp, uid, data)
}

fn signed_pack_with_ayaka_name(name: &str) -> Result<Data, String> {
    use sha2::{Digest, Sha256};
    let mut value: Value =
        serde_json::from_slice(&bundled_bytes()?).map_err(|error| error.to_string())?;
    let characters = value
        .get_mut("characters")
        .and_then(Value::as_array_mut)
        .ok_or("bundled pack lacks characters")?;
    let mut updated = false;
    for character in characters {
        if character.get("key").and_then(Value::as_str) == Some("KamisatoAyaka") {
            character["name"] = json!(name);
            updated = true;
        }
    }
    if !updated {
        return Err("bundled pack lacks KamisatoAyaka".to_owned());
    }
    let object = value.as_object_mut().ok_or("pack must be an object")?;
    object.remove("checksum");
    let payload = serde_json::to_vec(&value).map_err(|error| error.to_string())?;
    let checksum = crate::hex::encode_lower(&Sha256::digest(&payload));
    let mut signed = payload;
    signed.pop();
    signed.extend_from_slice(format!(",\"checksum\":\"{checksum}\"}}").as_bytes());
    Data::parse(&signed)
}

// Baseline before #316 on this 90-character fixture (debug): about 1.2 s per
// select, 193 SQLite connections, 647 JSON decodes, 90 roster-card projections
// and one planner recompute. The cached path reuses roster, equipment and
// planner entries with at most one presets read and zero inventory decodes;
// assertions count cache hits/misses instead of wall-clock time.
#[expect(
    clippy::too_many_lines,
    reason = "one regression test covers prime, detail switching and back navigation on the large fixture"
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

    with_bridge_harness(
        &temp,
        profile(UID_A),
        |bridge, _profile, _revisions, _enc| {
            reset_store_metrics();
            bridge.snapshot_cache().reset_stats();
            bridge.prime_cache();
            let prime_store = genshin_go_core::test_metrics::snapshot();
            assert_eq!(prime_store.json_decodes, 3);
            assert!(prime_store.connections <= 9, "{prime_store:?}");
            assert!(prime_store.rows < 64, "{prime_store:?}");
            let prime_cache = bridge.snapshot_cache().stats();
            assert_cache_usage(&prime_cache, CacheFamily::RosterSource, 1, 1);
            assert_cache_usage(&prime_cache, CacheFamily::Equipment, 0, 1);
            assert_cache_usage(&prime_cache, CacheFamily::RosterCards, 0, 1);
            assert_cache_usage(&prime_cache, CacheFamily::Detail, 0, 0);
            assert_cache_usage(&prime_cache, CacheFamily::Counts, 0, 1);
            assert_cache_usage(&prime_cache, CacheFamily::Planner, 0, 1);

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

            reset_store_metrics();
            bridge.snapshot_cache().reset_stats();
            let again = json_value(&bridge.snapshot());
            assert_eq!(again, json_value(&profile_snapshot_from_value(&primed)));
            let hit_store = genshin_go_core::test_metrics::snapshot();
            assert_eq!(hit_store.connections, 0, "{hit_store:?}");
            assert_eq!(hit_store.rows, 0, "{hit_store:?}");
            assert_eq!(hit_store.json_decodes, 0, "{hit_store:?}");
            let hit_cache = bridge.snapshot_cache().stats();
            assert_cache_usage(&hit_cache, CacheFamily::RosterSource, 0, 0);
            assert_cache_usage(&hit_cache, CacheFamily::Equipment, 0, 0);
            assert_cache_usage(&hit_cache, CacheFamily::RosterCards, 1, 0);
            assert_cache_usage(&hit_cache, CacheFamily::Detail, 0, 0);
            assert_cache_usage(&hit_cache, CacheFamily::Counts, 1, 0);
            assert_cache_usage(&hit_cache, CacheFamily::Planner, 1, 0);

            let mut last = Value::Null;
            for identity in [&identity0, &identity1, &identity0] {
                reset_store_metrics();
                bridge.snapshot_cache().reset_stats();
                last = with_bridge_json(|bridge| {
                    *bridge.0.selected.borrow_mut() = Some(identity.clone());
                });
                let store = genshin_go_core::test_metrics::snapshot();
                let cache = bridge.snapshot_cache().stats();
                assert_eq!(last["detail"]["identity"], identity.as_str());
                assert_eq!(store.json_decodes, 0, "{store:?}");
                assert!(store.connections <= 1, "{store:?}");
                assert!(store.rows <= 16, "{store:?}");
                assert_cache_usage(&cache, CacheFamily::RosterSource, 1, 0);
                assert_cache_usage(&cache, CacheFamily::Equipment, 1, 0);
                assert_cache_usage(&cache, CacheFamily::RosterCards, 1, 0);
                assert_cache_usage(&cache, CacheFamily::Counts, 1, 0);
                assert_cache_usage(&cache, CacheFamily::Planner, 1, 0);
                assert_eq!(cache.hits(CacheFamily::Detail), 0, "{cache:?}");
                assert_eq!(cache.misses(CacheFamily::Detail), 1, "{cache:?}");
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

            reset_store_metrics();
            bridge.snapshot_cache().reset_stats();
            let back = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = None;
            });
            let back_store = genshin_go_core::test_metrics::snapshot();
            let back_cache = bridge.snapshot_cache().stats();
            assert!(back["detail"].is_null());
            assert_eq!(back_store.connections, 0);
            assert_eq!(back_store.json_decodes, 0);
            assert_eq!(back_store.rows, 0);
            assert_cache_usage(&back_cache, CacheFamily::RosterSource, 0, 0);
            assert_cache_usage(&back_cache, CacheFamily::Equipment, 0, 0);
            assert_cache_usage(&back_cache, CacheFamily::RosterCards, 1, 0);
            assert_cache_usage(&back_cache, CacheFamily::Detail, 0, 0);
            assert_cache_usage(&back_cache, CacheFamily::Counts, 1, 0);
            assert_cache_usage(&back_cache, CacheFamily::Planner, 1, 0);
            assert!(fixture.artifacts >= 800);
            assert!(fixture.materials >= 1200);
            Ok(())
        },
    )
}

#[test]
fn roster_and_inventory_cache_expire_on_domain_revisions() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-revisions", &[UID_A])?;
    let ayaka = character("1001", "KamisatoAyaka", "Cryo");
    genshin_go_core::roster::save_captured(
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

    with_bridge_harness(
        &temp,
        profile(UID_A),
        |bridge, _profile, revisions, _enc| {
            bridge.prime_cache();
            let selected = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
            });
            assert_eq!(selected["detail"]["weapon"]["key"], "MistsplitterReforged");

            let updated_roster = vec![ayaka.clone(), character("1002", "Amber", "Pyro")];
            genshin_go_core::roster::save_captured(
                &temp,
                UID_A,
                &updated_roster,
                1_760_000_001_000,
                1_760_000_001_100,
            )?
            .ok_or_else(|| "roster update was rejected".to_owned())?;
            revisions.notify(changes(true, false, false));
            reset_store_metrics();
            let snapshot = json_value(&bridge.snapshot());
            let store = genshin_go_core::test_metrics::snapshot();
            assert_eq!(
                snapshot["roster"]["cards"].as_array().map(Vec::len),
                Some(2)
            );
            assert_eq!(snapshot["detail"]["identity"], "1001");
            assert_eq!(store.json_decodes, 1, "{store:?}");
            reset_store_metrics();
            let repeated = json_value(&bridge.snapshot());
            assert_eq!(repeated, snapshot);
            assert_eq!(
                store_connection_count(),
                0,
                "unchanged snapshot must hit caches"
            );

            crate::inventory::save_captured_inventory(
                &temp,
                UID_A,
                &sample_inventory("StaffOfHoma", "KamisatoAyaka"),
                1_760_000_002_000,
            )?;
            revisions.notify(changes(false, false, true));
            reset_store_metrics();
            let snapshot = json_value(&bridge.snapshot());
            let store = genshin_go_core::test_metrics::snapshot();
            assert_eq!(snapshot["detail"]["weapon"]["key"], "StaffOfHoma");
            assert_eq!(
                snapshot["roster"]["cards"][0]["weapon"]["key"],
                "StaffOfHoma"
            );
            assert_eq!(store.json_decodes, 2, "{store:?}");
            reset_store_metrics();
            let repeated = json_value(&bridge.snapshot());
            assert_eq!(repeated, snapshot);
            assert_eq!(
                store_connection_count(),
                0,
                "unchanged snapshot must hit caches"
            );

            let edited = with_bridge_json(|bridge| bridge.open_create("1001", "KamisatoAyaka"));
            assert_eq!(
                edited["detail"]["presets"]["editor"]["title"],
                "新建圣遗物预设 · 神里绫华"
            );
            reset_store_metrics();
            let repeated = json_value(&bridge.snapshot());
            assert_eq!(repeated, edited);
            assert_eq!(
                store_connection_count(),
                0,
                "unchanged snapshot must hit caches"
            );
            Ok(())
        },
    )
}

#[test]
fn uid_switch_clears_selected_and_reloads_caches() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-uid-switch", &[UID_A, UID_B])?;
    genshin_go_core::roster::save_captured(
        &temp,
        UID_A,
        &[character("1001", "KamisatoAyaka", "Cryo")],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    genshin_go_core::roster::save_captured(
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

    with_bridge_harness(
        &temp,
        initial,
        |bridge, profile_signal, _revisions, _enc| {
            bridge.prime_cache();
            let selected = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
            });
            assert_eq!(selected["detail"]["identity"], "1001");

            profile_signal.update(|profile| {
                profile.active_uid = Some(UID_B.to_owned());
            });
            reset_store_metrics();
            let switched = json_value(&bridge.snapshot());
            let store = genshin_go_core::test_metrics::snapshot();
            assert_eq!(switched["activeUid"], UID_B);
            assert!(switched["detail"].is_null());
            assert_eq!(switched["roster"]["cards"][0]["identity"], "2001");
            assert_eq!(
                switched["roster"]["cards"][0]["weapon"]["key"],
                "StaffOfHoma"
            );
            assert_eq!(store.json_decodes, 3, "{store:?}");

            reset_store_metrics();
            let detail = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("2001".to_owned());
            });
            let store = genshin_go_core::test_metrics::snapshot();
            assert_eq!(detail["detail"]["identity"], "2001");
            assert_eq!(detail["detail"]["weapon"]["key"], "StaffOfHoma");
            assert_eq!(store.json_decodes, 0, "{store:?}");
            Ok(())
        },
    )
}

#[test]
fn empty_inventory_empty_roster_and_no_uid_project_safely() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-empty", &[UID_EMPTY, UID_NO_ROSTER])?;
    genshin_go_core::roster::save_captured(
        &temp,
        UID_EMPTY,
        &[character("1001", "KamisatoAyaka", "Cryo")],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    let mut initial = profile(UID_EMPTY);
    initial.uids = vec![UID_EMPTY.to_owned(), UID_NO_ROSTER.to_owned()];

    with_bridge_harness(
        &temp,
        initial,
        |bridge, profile_signal, _revisions, _enc| {
            reset_store_metrics();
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

            reset_store_metrics();
            let detail = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
            });
            let store = genshin_go_core::test_metrics::snapshot();
            assert_eq!(detail["detail"]["identity"], "1001");
            assert_eq!(detail["detail"]["weapon"]["equipped"], false);
            assert_eq!(detail["detail"]["artifacts"]["hasSnapshot"], false);
            assert_eq!(detail["detail"]["artifacts"]["count"], 0);
            assert_eq!(detail["detail"]["presets"]["cards"], json!([]));
            assert_eq!(store.json_decodes, 0, "{store:?}");
            assert!(store.connections <= 1, "{store:?}");

            profile_signal.update(|profile| {
                profile.active_uid = Some(UID_NO_ROSTER.to_owned());
            });
            let empty = json_value(&bridge.snapshot());
            assert_eq!(empty["activeUid"], UID_NO_ROSTER);
            assert_eq!(empty["roster"]["state"], "empty");
            assert_eq!(empty["roster"]["cards"], json!([]));
            assert!(empty["detail"].is_null());
            let missing = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("9999".to_owned());
            });
            assert!(missing["detail"].is_null());

            profile_signal.update(|profile| {
                profile.active_uid = None;
            });
            let no_uid = json_value(&bridge.snapshot());
            assert_eq!(no_uid["activeUid"], Value::Null);
            assert_eq!(no_uid["roster"]["state"], "noUid");
            assert_eq!(no_uid["planner"]["state"], "noUid");
            assert!(no_uid["detail"].is_null());
            Ok(())
        },
    )
}

#[test]
fn growth_dashboard_reuses_revision_cache_and_invalidates_on_mutation() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-growth", &[UID_A])?;
    genshin_go_core::roster::save_captured(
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

    with_bridge_harness(
        &temp,
        profile(UID_A),
        |bridge, _profile, revisions, _enc| {
            reset_store_metrics();
            let first = growth_dashboard(UID_A);
            assert_eq!(first["ok"], true);
            let first_store = genshin_go_core::test_metrics::snapshot();
            assert!(first_store.connections > 0, "{first_store:?}");
            assert!(first_store.rows >= 300, "{first_store:?}");

            reset_store_metrics();
            let second = growth_dashboard(UID_A);
            assert_eq!(first, second);
            let hit_store = genshin_go_core::test_metrics::snapshot();
            assert_eq!(hit_store.connections, 0, "{hit_store:?}");
            assert_eq!(hit_store.rows, 0, "{hit_store:?}");
            assert_eq!(hit_store.json_decodes, 0, "{hit_store:?}");

            let saved = json_value(&crate::growth::bridge::save_plan(
                &crate::growth::contracts::GrowthSaveRequest {
                    uid: UID_A.to_owned(),
                    kind: crate::growth::contracts::GrowthKind::Character,
                    item_key: "10000021".to_owned(),
                    current: ["1", "0", "1", "1", "1"]
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                    target: ["2", "0", "1", "1", "1"]
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                },
            ));
            assert_eq!(saved["ok"], true, "{saved}");
            assert_eq!(revisions.stamp().growth, 1);
            reset_store_metrics();
            let snapshot = json_value(&bridge.snapshot());
            assert_eq!(snapshot["counts"]["growth"], 1);
            assert!(store_connection_count() > 0);
            let dashboard = growth_dashboard(UID_A);
            assert_eq!(dashboard["ok"], true);
            assert_eq!(
                dashboard["plans"]["character"].as_array().map(Vec::len),
                Some(1)
            );
            reset_store_metrics();
            let dashboard_hit = growth_dashboard(UID_A);
            assert_eq!(dashboard, dashboard_hit);
            assert_eq!(store_connection_count(), 0);

            let deleted = json_value(&crate::growth::bridge::delete_plan(
                "character",
                "10000021",
                UID_A,
            ));
            assert_eq!(deleted["ok"], true, "{deleted}");
            assert_eq!(revisions.stamp().growth, 2);
            let snapshot = json_value(&bridge.snapshot());
            assert_eq!(snapshot["counts"]["growth"], 0);
            let dashboard = growth_dashboard(UID_A);
            assert_eq!(
                dashboard["plans"]["character"].as_array().map(Vec::len),
                Some(0)
            );
            Ok(())
        },
    )
}

#[test]
fn preset_mutations_refresh_projection_and_reuse_cache() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-presets", &[UID_A])?;
    let ayaka = character("1001", "KamisatoAyaka", "Cryo");
    genshin_go_core::roster::save_captured(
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
    let projection = crate::inventory::equipment_projection(&temp, UID_A)?;
    let warehouse = projection
        .artifacts
        .as_ref()
        .map_err(Clone::clone)?
        .as_ref()
        .ok_or_else(|| "missing artifact projection".to_owned())?
        .warehouse
        .clone();
    let instance = warehouse
        .first()
        .ok_or_else(|| "missing warehouse artifact".to_owned())?
        .instance_guid
        .clone();

    with_bridge_harness(
        &temp,
        profile(UID_A),
        |bridge, _profile, _revisions, _enc| {
            bridge.prime_cache();
            let initial = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
            });
            assert_eq!(initial["counts"]["presets"], 0);
            assert_eq!(initial["detail"]["presets"]["cards"], json!([]));
            reset_store_metrics();
            assert_eq!(json_value(&bridge.snapshot()), initial);
            assert_eq!(store_connection_count(), 0);

            let binding = PresetSlotBinding {
                slot: Slot::Flower,
                instance_guid: instance.clone(),
                fingerprint: instance,
                set_key: "GladiatorsFinale".to_owned(),
                rarity: 5,
                level: 20,
                main_stat_key: "hp".to_owned(),
            };
            let preset_id = crate::presets::save_preset(
                &temp,
                &PresetDraft {
                    uid: UID_A.to_owned(),
                    character_guid: "1001".to_owned(),
                    config_id: "10000002".to_owned(),
                    character_name: "KamisatoAyaka".to_owned(),
                    name: "缓存预设".to_owned(),
                    slots: vec![binding.clone()],
                },
            )?;
            bridge.0.auto_wear.notify_preset_automation_changed();
            reset_store_metrics();
            let added = json_value(&bridge.snapshot());
            assert!(store_connection_count() > 0);
            assert_eq!(added["counts"]["presets"], 1);
            assert_eq!(
                added["detail"]["presets"]["cards"].as_array().map(Vec::len),
                Some(1)
            );
            reset_store_metrics();
            assert_eq!(json_value(&bridge.snapshot()), added);
            assert_eq!(store_connection_count(), 0);

            crate::presets::update_preset(&temp, UID_A, preset_id, "缓存预设·改", &[binding])?;
            bridge.0.auto_wear.notify_preset_automation_changed();
            reset_store_metrics();
            let renamed = json_value(&bridge.snapshot());
            assert!(store_connection_count() > 0);
            assert_eq!(
                renamed["detail"]["presets"]["cards"][0]["name"],
                "缓存预设·改"
            );
            reset_store_metrics();
            assert_eq!(json_value(&bridge.snapshot()), renamed);
            assert_eq!(store_connection_count(), 0);
            Ok(())
        },
    )
}

#[test]
fn data_pack_hot_update_refreshes_projection_and_invalidates_cache() -> Result<(), String> {
    let temp = TempDb::with_uids("profile-cache-data-pack", &[UID_A])?;
    let ayaka = character("1001", "KamisatoAyaka", "Cryo");
    genshin_go_core::roster::save_captured(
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
    let replacement = Arc::new(signed_pack_with_ayaka_name("神里绫华·热更")?);

    with_bridge_harness(
        &temp,
        profile(UID_A),
        |bridge, _profile, revisions, encyclopedia| {
            bridge.prime_cache();
            let initial = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
            });
            let initial_name = initial["detail"]["name"]
                .as_str()
                .ok_or_else(|| "missing detail name".to_owned())?
                .to_owned();
            assert_ne!(initial_name, "神里绫华·热更");
            assert_eq!(initial["roster"]["cards"][0]["name"], json!(initial_name));

            encyclopedia.install_pack_for_test(replacement);
            reset_store_metrics();
            let updated = json_value(&bridge.snapshot());
            assert!(
                store_connection_count() > 0,
                "data revision must miss caches"
            );
            assert_eq!(updated["detail"]["name"], "神里绫华·热更");
            assert_eq!(updated["roster"]["cards"][0]["name"], "神里绫华·热更");
            assert_eq!(
                revisions.stamp().data,
                DataRevision::Pack(encyclopedia.revision())
            );
            reset_store_metrics();
            let repeated = json_value(&bridge.snapshot());
            assert_eq!(repeated, updated);
            assert_eq!(
                store_connection_count(),
                0,
                "data revision cache must hit next"
            );
            Ok(())
        },
    )
}

struct MatrixKeys {
    roster_cards: crate::profile::cache::RosterCardsKey,
    detail: crate::profile::cache::DetailKey,
    planner: crate::profile::cache::PlannerKey,
    counts: crate::profile::cache::CountsKey,
    growth_dashboard: crate::profile::cache::GrowthDashboardKey,
    artifact: crate::inventory::analysis::ArtifactRevisionKey,
}

fn matrix_keys(stamp: crate::role_data::RoleDataStamp) -> MatrixKeys {
    MatrixKeys {
        roster_cards: crate::profile::cache::RosterCardsKey {
            uid: UID_A.to_owned(),
            roster_revision: stamp.roster,
            inventory_revision: stamp.inventory,
            data: stamp.data,
        },
        detail: crate::profile::cache::DetailKey {
            uid: UID_A.to_owned(),
            identity: "1001".to_owned(),
            roster_revision: stamp.roster,
            inventory_revision: stamp.inventory,
            presets_revision: stamp.presets,
            data: stamp.data,
            ui_revision: 0,
            proxy_status: GameProxyStatus::Disconnected,
            proxy_event_revision: 0,
        },
        planner: crate::profile::cache::PlannerKey {
            uid: Some(UID_A.to_owned()),
            roster_revision: stamp.roster,
            inventory_revision: stamp.inventory,
            planner_revision: stamp.planner,
            data: stamp.data,
            state_revision: 0,
        },
        counts: crate::profile::cache::CountsKey {
            uid: UID_A.to_owned(),
            growth_revision: stamp.growth,
            presets_revision: stamp.presets,
        },
        growth_dashboard: crate::profile::cache::GrowthDashboardKey {
            uid: UID_A.to_owned(),
            roster_revision: stamp.roster,
            growth_revision: stamp.growth,
            inventory_revision: stamp.inventory,
            data: stamp.data,
            local_day: "2026-12-29".to_owned(),
        },
        artifact: crate::inventory::analysis::ArtifactRevisionKey {
            build_target_revision: stamp.planner,
            data_revision: stamp.data,
        },
    }
}

fn cached_analysis_for_test() -> CachedAnalysis {
    CachedAnalysis {
        uid: UID_A.to_owned(),
        snapshot_id: 1,
        settings: artifact_engine::TriageSettings::default(),
        artifacts: Vec::new(),
        report: artifact_engine::TriageReport {
            results: Vec::new(),
            summary: artifact_engine::TriageSummary::default(),
        },
        filters: artifact_engine::builds::filters::FilterPlan {
            sets: Vec::new(),
            target_count: 0,
            clause_count: 0,
        },
        estimated_bytes: 64,
    }
}

fn cached_enhancement_for_test() -> CachedEnhancement {
    CachedEnhancement {
        uid: UID_A.to_owned(),
        snapshot_id: 1,
        artifacts: Vec::new(),
        analysis: artifact_engine::EnhanceAnalysis {
            cancelled: false,
            targets: Vec::new(),
            candidates: Vec::new(),
            excluded_count: 0,
            total_candidates: 0,
        },
        estimated_bytes: 64,
    }
}

fn assert_revision_matrix_for(
    changes: RoleDataChanges,
    data_revision: Option<DataRevision>,
    check: impl FnOnce(&MatrixKeys, &MatrixKeys),
) {
    let revisions = RoleDataRevisions::new();
    let before = matrix_keys(revisions.stamp());
    if let Some(data_revision) = data_revision {
        revisions.sync_data(data_revision);
    } else {
        revisions.notify(changes);
    }
    let after = matrix_keys(revisions.stamp());
    check(&before, &after);
}

#[expect(
    clippy::too_many_lines,
    reason = "one revision matrix asserts each cache family hits or misses on every revision kind"
)]
#[test]
fn revision_matrix_invalidates_each_cache_family_by_dependency() -> Result<(), String> {
    let cases = [
        (RoleDataChanges::growth_only(), None, "growth"),
        (RoleDataChanges::planner_only(), None, "planner"),
        (RoleDataChanges::presets_only(), None, "presets"),
        (
            RoleDataChanges::data_only(),
            Some(DataRevision::Pack(1)),
            "data",
        ),
    ];
    {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        for (changes, data_revision, label) in cases {
            assert_revision_matrix_for(changes, data_revision, |before, after| match label {
                "growth" => {
                    assert_eq!(before.roster_cards, after.roster_cards);
                    assert_eq!(before.detail, after.detail);
                    assert_eq!(before.planner, after.planner);
                    assert_eq!(before.artifact, after.artifact);
                    assert_ne!(before.counts, after.counts);
                    assert_ne!(before.growth_dashboard, after.growth_dashboard);
                }
                "planner" => {
                    assert_eq!(before.roster_cards, after.roster_cards);
                    assert_eq!(before.detail, after.detail);
                    assert_eq!(before.counts, after.counts);
                    assert_eq!(before.growth_dashboard, after.growth_dashboard);
                    assert_ne!(before.planner, after.planner);
                    assert_ne!(before.artifact, after.artifact);
                }
                "presets" => {
                    assert_eq!(before.roster_cards, after.roster_cards);
                    assert_eq!(before.planner, after.planner);
                    assert_eq!(before.growth_dashboard, after.growth_dashboard);
                    assert_eq!(before.artifact, after.artifact);
                    assert_ne!(before.detail, after.detail);
                    assert_ne!(before.counts, after.counts);
                }
                "data" => {
                    assert_ne!(before.roster_cards, after.roster_cards);
                    assert_ne!(before.detail, after.detail);
                    assert_ne!(before.planner, after.planner);
                    assert_ne!(before.growth_dashboard, after.growth_dashboard);
                    assert_ne!(before.artifact, after.artifact);
                    assert_eq!(before.counts, after.counts);
                }
                _ => unreachable!("matrix case"),
            });
        }
    }

    let temp = TempDb::with_uids("profile-cache-matrix", &[UID_A])?;
    genshin_go_core::roster::save_captured(
        &temp,
        UID_A,
        &[character("1001", "KamisatoAyaka", "Cryo")],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    crate::inventory::save_captured_inventory(
        &temp,
        UID_A,
        &sample_inventory("MistsplitterReforged", "KamisatoAyaka"),
        1_760_000_000_000,
    )?;
    let replacement = Arc::new(Data::parse(&bundled_bytes()?)?);

    with_bridge_harness(
        &temp,
        profile(UID_A),
        |bridge, _profile, revisions, encyclopedia| {
            let _ = ArtifactAnalysis::revision_key();
            bridge.prime_cache();
            let _ = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
            });
            let _ = growth_dashboard(UID_A);

            reset_store_metrics();
            let base = json_value(&bridge.snapshot());
            assert_eq!(json_value(&bridge.snapshot()), base);
            assert_eq!(
                store_connection_count(),
                0,
                "unchanged snapshot must hit every cache"
            );

            let mut triage = TriageCache::default();
            triage.insert(cached_analysis_for_test());
            let mut enhance = EnhanceCache::default();
            enhance.insert(cached_enhancement_for_test());
            assert!(
                triage
                    .get(UID_A, 1, artifact_engine::TriageSettings::default())
                    .is_some()
            );
            assert!(enhance.get(UID_A, 1).is_some());

            revisions.notify(RoleDataChanges::growth_only());
            assert!(
                triage
                    .get(UID_A, 1, artifact_engine::TriageSettings::default())
                    .is_some(),
                "growth edits must not invalidate triage"
            );
            assert!(
                enhance.get(UID_A, 1).is_some(),
                "growth edits must keep enhance cache"
            );
            reset_store_metrics();
            let growth_changed = json_value(&bridge.snapshot());
            assert!(
                store_connection_count() > 0,
                "counts cache must miss on growth revision"
            );
            assert_eq!(growth_changed["detail"], base["detail"]);
            reset_store_metrics();
            assert_eq!(json_value(&bridge.snapshot()), growth_changed);
            assert_eq!(store_connection_count(), 0);
            reset_store_metrics();
            let _ = growth_dashboard(UID_A);
            assert!(
                store_connection_count() > 0,
                "growth dashboard must miss on growth revision"
            );
            reset_store_metrics();
            let _ = growth_dashboard(UID_A);
            assert_eq!(store_connection_count(), 0);

            revisions.notify(RoleDataChanges::presets_only());
            assert!(
                triage
                    .get(UID_A, 1, artifact_engine::TriageSettings::default())
                    .is_some()
            );
            assert!(enhance.get(UID_A, 1).is_some());
            reset_store_metrics();
            let preset_changed = json_value(&bridge.snapshot());
            assert!(
                store_connection_count() > 0,
                "detail/counts caches must miss on presets revision"
            );
            assert_eq!(preset_changed["roster"], base["roster"]);
            reset_store_metrics();
            assert_eq!(json_value(&bridge.snapshot()), preset_changed);
            assert_eq!(store_connection_count(), 0);

            revisions.notify(RoleDataChanges::planner_only());
            assert!(
                triage
                    .get(UID_A, 1, artifact_engine::TriageSettings::default())
                    .is_none(),
                "planner revision must invalidate triage"
            );
            assert!(
                enhance.get(UID_A, 1).is_none(),
                "planner revision must invalidate enhance"
            );
            reset_store_metrics();
            let planner_changed = json_value(&bridge.snapshot());
            assert!(
                store_connection_count() > 0,
                "planner cache must miss on planner revision"
            );
            assert_eq!(planner_changed["detail"], preset_changed["detail"]);
            reset_store_metrics();
            assert_eq!(json_value(&bridge.snapshot()), planner_changed);
            assert_eq!(store_connection_count(), 0);

            triage.insert(cached_analysis_for_test());
            enhance.insert(cached_enhancement_for_test());
            encyclopedia.install_pack_for_test(replacement.clone());
            bridge.refresh_data_revision();
            assert_eq!(
                revisions.stamp().data,
                DataRevision::Pack(encyclopedia.revision())
            );
            assert!(
                triage
                    .get(UID_A, 1, artifact_engine::TriageSettings::default())
                    .is_none()
            );
            assert!(enhance.get(UID_A, 1).is_none());
            reset_store_metrics();
            let data_changed = json_value(&bridge.snapshot());
            assert!(
                store_connection_count() > 0,
                "data revision must miss profile caches"
            );
            reset_store_metrics();
            assert_eq!(json_value(&bridge.snapshot()), data_changed);
            assert_eq!(store_connection_count(), 0);
            Ok(())
        },
    )
}

#[test]
fn planner_target_mutation_refreshes_snapshot_and_invalidates_analysis_revision()
-> Result<(), String> {
    let temp = TempDb::with_uids("profile-planner-action", &[UID_A])?;
    genshin_go_core::roster::save_captured(
        &temp,
        UID_A,
        &board_characters(),
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    crate::inventory::save_captured_inventory(
        &temp,
        UID_A,
        &sample_inventory("DullBlade", "Traveler"),
        1_760_000_000_000,
    )?;
    with_bridge_harness(
        &temp,
        profile(UID_A),
        |bridge, _profile, revisions, _enc| {
            bridge.prime_cache();
            let _ = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
            });
            let before = json_value(&bridge.snapshot());
            assert_eq!(
                before["planner"]["targets"].as_array().map(Vec::len),
                Some(0)
            );
            let planner_revision = revisions.stamp().planner;
            reset_store_metrics();
            let after = with_bridge_json(|bridge| {
                bridge.invalidate_planner_revision();
                let Some(uid) = bridge.active_uid() else {
                    return;
                };
                let Ok(db) = bridge.database() else {
                    return;
                };
                let data = bridge.encyclopedia_data();
                bridge.with_planner(|state| {
                    let result = crate::planner::add_target(&db, &uid, data.as_deref(), "1001");
                    crate::planner::apply_action_result(state, Some(&uid), result, true);
                });
            });
            assert!(store_connection_count() > 0);
            assert_eq!(revisions.stamp().planner, planner_revision + 1);
            assert_eq!(
                after["planner"]["targets"].as_array().map(Vec::len),
                Some(1),
                "{}",
                after["planner"]
            );
            let mut triage = TriageCache::default();
            triage.insert(cached_analysis_for_test());
            assert!(
                triage
                    .get(UID_A, 1, artifact_engine::TriageSettings::default())
                    .is_some()
            );
            revisions.notify(RoleDataChanges::planner_only());
            assert!(
                triage
                    .get(UID_A, 1, artifact_engine::TriageSettings::default())
                    .is_none()
            );
            Ok(())
        },
    )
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
    genshin_go_core::roster::save_captured(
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

    with_bridge_harness(
        &temp,
        profile(UID_A),
        |bridge, _profile, _revisions, _enc| {
            bridge.prime_cache();
            let snapshot = with_bridge_json(|bridge| {
                *bridge.0.selected.borrow_mut() = Some("1001".to_owned());
            });
            let card = &snapshot["detail"]["presets"]["cards"][0];
            assert_eq!(card["characterIdentity"], "1001");
            assert_eq!(card["characterKey"], "Traveler");
            assert_eq!(card["characterName"], "旅行者");
            assert_eq!(card["characterIcon"]["kind"], "character");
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

            let created = with_bridge_json(|bridge| {
                bridge.open_create("1001", "Traveler");
            });
            let editor = &created["detail"]["presets"]["editor"];
            assert_eq!(editor["title"], "新建圣遗物预设 · 旅行者");
            assert_eq!(editor["characterName"], "旅行者");
            assert_eq!(editor["characterIcon"]["kind"], "character");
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
            let edited = with_bridge_json(|bridge| {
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
        },
    )
}

#[test]
fn preset_checklist_uses_agent_artifacts_for_borrow_ready_mismatch_and_missing()
-> Result<(), String> {
    let temp = TempDb::with_uids("profile-preset-agent-board", &[UID_A])?;
    let characters = board_characters();
    genshin_go_core::roster::save_captured(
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
        |bridge, _profile, _revisions, _enc| {
            bridge.prime_cache();
            let snapshot = with_bridge_json(|bridge| {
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

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "one loopback contract maps every profile icon kind, override and fallback to a real response"
)]
async fn loopback_real_image_contract_covers_nahida_icon_kinds_and_overrides() -> Result<(), String>
{
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use std::sync::{Arc, Mutex};

    let temp = TempDb::with_uids("profile-icon-loopback", &[UID_A])?;
    let data = fixture_data()?;
    let png = STANDARD
        .decode(crate::daily_note_fixture_images::AVATARS[0])
        .map_err(|error| error.to_string())?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    let requested = Arc::new(Mutex::new(Vec::<String>::new()));
    let requested_for_server = Arc::clone(&requested);
    let payload = png.clone();
    let server = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let payload = payload.clone();
            let requested = Arc::clone(&requested_for_server);
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut chunk = [0_u8; 1024];
                loop {
                    let read = match tokio::io::AsyncReadExt::read(&mut socket, &mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(read) => read,
                    };
                    request.extend_from_slice(&chunk[..read]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                let head = String::from_utf8_lossy(&request);
                if let Some(path) = head.split_whitespace().nth(1)
                    && let Ok(mut log) = requested.lock()
                {
                    log.push(path.to_owned());
                }
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, header.as_bytes()).await;
                let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, &payload).await;
                let _ = tokio::io::AsyncWriteExt::shutdown(&mut socket).await;
            });
        }
    });
    let origin = format!("http://{address}");
    let cache = ImageCache::open_loopback_for_test(&temp.app_data().image_cache_dir(), &origin)
        .ok_or("loopback cache should open")?;
    let requests = [
        json!({ "kind": "character", "key": "Nahida", "configId": "10000073", "rarity": 5 }),
        json!({ "kind": "gacha", "key": "Nahida", "configId": "10000073", "rarity": 5 }),
        json!({ "kind": "gacha", "key": "Amber", "configId": "10000021", "rarity": 4 }),
        json!({ "kind": "gacha", "key": "Furina", "configId": "10000089", "rarity": 5 }),
        json!({ "kind": "weapon", "key": "SplendorOfTranquilWaters", "rarity": 5 }),
        json!({ "kind": "weapon", "key": "DullBlade", "rarity": 3 }),
        json!({ "kind": "artifact", "setKey": "GoldenTroupe", "slot": "flower", "rarity": 5 }),
        json!({ "kind": "artifact", "setKey": "GoldenTroupe", "slot": "plume", "rarity": 5 }),
        json!({ "kind": "artifact", "setKey": "GoldenTroupe", "slot": "sands", "rarity": 5 }),
        json!({ "kind": "artifact", "setKey": "GoldenTroupe", "slot": "goblet", "rarity": 5 }),
        json!({ "kind": "artifact", "setKey": "GoldenTroupe", "slot": "circlet", "rarity": 5 }),
        json!({ "kind": "artifact", "setKey": "BlizzardStrayer", "slot": "flower", "rarity": 5 }),
        json!({ "kind": "artifact", "setKey": "BlizzardStrayer", "slot": "plume", "rarity": 5 }),
        json!({ "kind": "artifact", "setKey": "BlizzardStrayer", "slot": "sands", "rarity": 5 }),
        json!({ "kind": "artifact", "setKey": "BlizzardStrayer", "slot": "goblet", "rarity": 5 }),
        json!({ "kind": "artifact", "setKey": "BlizzardStrayer", "slot": "circlet", "rarity": 5 }),
        json!({ "kind": "item", "key": "EelMeat", "rarity": 1 }),
        json!({ "kind": "item", "key": "Mora", "rarity": 1 }),
        json!({ "kind": "skill", "key": "Nahida", "slot": "elementalSkill", "element": "Dendro", "configId": "10000073", "rarity": 5 }),
        json!({ "kind": "skill", "key": "Nahida", "slot": "normalAttack", "element": "Dendro", "configId": "10000073", "rarity": 5 }),
        json!({ "kind": "skill", "key": "Nahida", "slot": "elementalBurst", "element": "Dendro", "configId": "10000073", "rarity": 5 }),
        json!({ "kind": "passive", "key": "Nahida", "element": "Dendro", "configId": "10000073", "index": "0", "rarity": 5 }),
        json!({ "kind": "constellation", "key": "Nahida", "element": "Dendro", "configId": "10000073", "index": "1", "rarity": 5 }),
        json!({ "kind": "skill", "key": "Amber", "slot": "normalAttack", "element": "Pyro", "configId": "10000021", "rarity": 4 }),
        json!({ "kind": "skill", "key": "Amber", "slot": "elementalSkill", "element": "Pyro", "configId": "10000021", "rarity": 4 }),
        json!({ "kind": "skill", "key": "Amber", "slot": "elementalBurst", "element": "Pyro", "configId": "10000021", "rarity": 4 }),
        json!({ "kind": "passive", "key": "Amber", "element": "Pyro", "configId": "10000021", "index": "0", "rarity": 4 }),
        json!({ "kind": "passive", "key": "Amber", "element": "Pyro", "configId": "10000021", "index": "1", "rarity": 4 }),
        json!({ "kind": "passive", "key": "Amber", "element": "Pyro", "configId": "10000021", "index": "2", "rarity": 4 }),
        json!({ "kind": "constellation", "key": "Amber", "element": "Pyro", "configId": "10000021", "index": "1", "rarity": 4 }),
        json!({ "kind": "constellation", "key": "Amber", "element": "Pyro", "configId": "10000021", "index": "2", "rarity": 4 }),
        json!({ "kind": "constellation", "key": "Amber", "element": "Pyro", "configId": "10000021", "index": "3", "rarity": 4 }),
        json!({ "kind": "constellation", "key": "Amber", "element": "Pyro", "configId": "10000021", "index": "4", "rarity": 4 }),
        json!({ "kind": "constellation", "key": "Amber", "element": "Pyro", "configId": "10000021", "index": "5", "rarity": 4 }),
        json!({ "kind": "constellation", "key": "Amber", "element": "Pyro", "configId": "10000021", "index": "6", "rarity": 4 }),
        json!({ "kind": "passive", "key": "RaidenShogun", "element": "Electro", "configId": "10000052", "index": "2", "rarity": 5 }),
    ];
    let mut urls = Vec::new();
    for request in &requests {
        let url = crate::icon_bridge::resolve_icon_request(&data, request)
            .map_err(|reason| format!("unresolved icon request {request}: {reason}"))?;
        assert!(
            crate::item_icon::trusted_https_url(&url).is_some(),
            "{request} => {url}"
        );
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(5), cache.load(&url))
            .await
            .map_err(|error| error.to_string())?;
        let path = outcome
            .cached_path()
            .ok_or_else(|| format!("{request} => {url} did not cache"))?;
        assert_eq!(std::fs::read(path).map_err(|error| error.to_string())?, png);
        urls.push((request.clone(), url));
    }

    let find = |kind: &str, other: &str| -> Result<String, String> {
        urls.iter()
            .find(|(request, _)| {
                request["kind"] == kind && (other.is_empty() || request[other].is_string())
            })
            .map(|(_, url)| url.clone())
            .ok_or_else(|| format!("missing {kind} result"))
    };
    let nahida_avatar = find("character", "")?;
    assert_eq!(
        nahida_avatar,
        "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/UI_AvatarIcon_Nahida.png"
    );
    let nahida_gacha = find("gacha", "")?;
    assert_ne!(
        nahida_gacha, nahida_avatar,
        "Nahida detail splash must not be her avatar"
    );
    assert_eq!(
        nahida_gacha,
        "https://upload-static.hoyoverse.com/hoyolab-wiki/2022/11/01/47826599/6e1e5196da96bd65e549abe7fa861915_3411839031089085040.png",
        "Nahida detail splash must come from the official HoYoWiki character page"
    );
    assert!(!nahida_gacha.contains("/character_icon/"));
    assert!(!nahida_gacha.contains("UI_AvatarIcon_"));
    assert!(!nahida_gacha.contains("UI_Gacha_AvatarImg_"));
    for key in ["Amber", "Furina"] {
        let gacha = urls
            .iter()
            .find(|(request, _)| request["kind"] == "gacha" && request["key"] == key)
            .map(|(_, url)| url.clone())
            .ok_or_else(|| format!("missing {key} gacha result"))?;
        let expected = if key == "Amber" {
            "https://bbs.hoyolab.com/hoyowiki/picture/character/%E5%AE%89%E6%9F%8F/avatar.png"
        } else {
            "https://upload-static.hoyoverse.com/hoyolab-wiki/2023/11/09/169177528/091538e3a538397a6f6a97725a293802_4677310585144326289.png"
        };
        assert_eq!(gacha, expected, "{key} official splash source");
        let entry = data
            .by_good_key(key)
            .ok_or_else(|| format!("missing {key} entry"))?;
        let config_id = if key == "Amber" {
            Some("10000021")
        } else {
            Some("10000089")
        };
        let avatar = crate::item_icon::character_icon_url(&data, entry, config_id)
            .ok_or_else(|| format!("missing {key} avatar"))?;
        assert_ne!(gacha, avatar, "{key} splash must not equal avatar");
        assert!(!gacha.contains("/character_icon/"), "{key} => {gacha}");
        assert!(!gacha.contains("UI_AvatarIcon_"), "{key} => {gacha}");
        assert!(
            crate::item_icon::trusted_https_url(&gacha).is_some(),
            "{key} => {gacha}"
        );
    }
    let weapon_override = urls
        .iter()
        .find(|(request, _)| {
            request["kind"] == "weapon" && request["key"] == "SplendorOfTranquilWaters"
        })
        .map(|(_, url)| url.clone())
        .ok_or("missing override weapon")?;
    assert!(weapon_override.starts_with("https://upload-static.hoyoverse.com/hoyolab-wiki/"));
    let weapon_equip = urls
        .iter()
        .find(|(request, _)| request["kind"] == "weapon" && request["key"] == "DullBlade")
        .map(|(_, url)| url.clone())
        .ok_or("missing equip weapon")?;
    assert_eq!(
        weapon_equip,
        "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_EquipIcon_Sword_Blunt.png"
    );
    for &(set_key, prefix) in &[
        (
            "GoldenTroupe",
            "https://upload-static.hoyoverse.com/hoyolab-wiki/",
        ),
        (
            "BlizzardStrayer",
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/",
        ),
    ] {
        for slot in ["flower", "plume", "sands", "goblet", "circlet"] {
            let url = urls
                .iter()
                .find(|(request, _)| {
                    request["kind"] == "artifact"
                        && request["setKey"] == set_key
                        && request["slot"] == slot
                })
                .map(|(_, url)| url.clone())
                .ok_or_else(|| format!("missing {set_key}:{slot}"))?;
            assert!(url.starts_with(prefix), "{set_key}:{slot} => {url}");
            assert!(
                std::path::Path::new(&url)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
                    && !url.contains("_4.png.png")
            );
        }
    }
    for (slot, suffix) in [
        ("flower", "4"),
        ("plume", "2"),
        ("sands", "5"),
        ("goblet", "1"),
        ("circlet", "3"),
    ] {
        let url = urls
            .iter()
            .find(|(request, _)| {
                request["kind"] == "artifact"
                    && request["setKey"] == "BlizzardStrayer"
                    && request["slot"] == slot
            })
            .map(|(_, url)| url.clone())
            .ok_or("missing BlizzardStrayer slot")?;
        assert_eq!(
            url,
            format!(
                "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_RelicIcon_14001_{suffix}.png"
            )
        );
    }
    let eel = urls
        .iter()
        .find(|(request, _)| request["kind"] == "item" && request["key"] == "EelMeat")
        .map(|(_, url)| url.clone())
        .ok_or("missing EelMeat")?;
    assert!(eel.starts_with("https://bbs.hoyolab.com/hoyowiki/picture/object/"));
    let mora = urls
        .iter()
        .find(|(request, _)| request["kind"] == "item" && request["key"] == "Mora")
        .map(|(_, url)| url.clone())
        .ok_or("missing Mora")?;
    assert_eq!(
        mora,
        "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_ItemIcon_202.png"
    );
    for kind in ["skill", "passive", "constellation"] {
        let matching: Vec<_> = urls
            .iter()
            .filter(|(request, _)| request["kind"] == kind && request["key"] == "Nahida")
            .collect();
        assert!(!matching.is_empty(), "{kind}");
        for (_, url) in matching {
            assert!(
                crate::item_icon::trusted_https_url(url).is_some(),
                "{kind} => {url}"
            );
            assert!(!url.contains("/equip/"), "{kind} must not hit equip: {url}");
        }
    }
    let raiden_entry = data
        .by_good_key("RaidenShogun")
        .ok_or("missing RaidenShogun")?;
    let raiden_avatar = crate::item_icon::character_icon_url(&data, raiden_entry, Some("10000052"))
        .ok_or("missing Raiden avatar")?;
    let raiden_passive = urls
        .iter()
        .find(|(request, _)| request["kind"] == "passive" && request["key"] == "RaidenShogun")
        .map(|(_, url)| url.clone())
        .ok_or("missing Raiden passive")?;
    assert_eq!(
        raiden_passive, raiden_avatar,
        "unmapped ability falls back to avatar"
    );

    let recorded = requested
        .lock()
        .map_err(|_| "request log poisoned".to_owned())?
        .clone();
    for (_, url) in &urls {
        let parsed = url::Url::parse(url).map_err(|error| error.to_string())?;
        assert!(
            recorded.iter().any(|path| path == parsed.path()),
            "loopback server did not receive {url} (recorded {recorded:?})"
        );
    }
    server.abort();
    Ok(())
}

fn strip_old_pack_icon_fields(value: &mut serde_json::Value) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    object.remove("gachaIconName");
    for key in ["normalAttack", "elementalSkill", "elementalBurst"] {
        if let Some(skill) = object.get_mut(key).and_then(|item| item.as_object_mut()) {
            skill.remove("iconName");
        }
    }
    for list_key in ["passives", "constellations"] {
        if let Some(list) = object
            .get_mut(list_key)
            .and_then(|item| item.as_array_mut())
        {
            for entry in list {
                if let Some(entry) = entry.as_object_mut() {
                    entry.remove("iconName");
                }
            }
        }
    }
    if let Some(depot) = object
        .get_mut("skillDepots")
        .and_then(|item| item.as_object_mut())
        .and_then(|depots| depots.get_mut("depot"))
    {
        strip_old_pack_icon_fields(depot);
        if let Some(depots) = depot
            .get_mut("skillDepots")
            .and_then(|item| item.as_array_mut())
        {
            for entry in depots {
                if let Some(skills) = entry.get_mut("skills") {
                    strip_old_pack_icon_fields(skills);
                }
            }
        }
    }
}

fn old_cache_pack_data() -> Result<Data, String> {
    use sha2::{Digest, Sha256};

    let mut value: serde_json::Value =
        serde_json::from_slice(&bundled_bytes()?).map_err(|error| error.to_string())?;
    let characters = value
        .get_mut("characters")
        .and_then(|item| item.as_array_mut())
        .ok_or("bundled pack lacks characters")?;
    for character in characters {
        strip_old_pack_icon_fields(character);
    }
    let object = value.as_object_mut().ok_or("pack must be an object")?;
    object.remove("checksum");
    let payload = serde_json::to_vec(&value).map_err(|error| error.to_string())?;
    let checksum = crate::hex::encode_lower(&Sha256::digest(&payload));
    let mut signed = payload;
    signed.pop();
    signed.extend_from_slice(format!(",\"checksum\":\"{checksum}\"}}").as_bytes());
    Data::parse(&signed)
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "the old-pack loopback contract walks Amber and Nahida abilities through real PNG responses"
)]
async fn old_cache_pack_ability_overrides_still_resolve_and_cache_real_images() -> Result<(), String>
{
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use std::sync::{Arc, Mutex};

    let temp = TempDb::with_uids("profile-icon-old-pack", &[UID_A])?;
    let data = old_cache_pack_data()?;
    let png = STANDARD
        .decode(crate::daily_note_fixture_images::AVATARS[0])
        .map_err(|error| error.to_string())?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    let requested = Arc::new(Mutex::new(Vec::<String>::new()));
    let requested_for_server = Arc::clone(&requested);
    let payload = png.clone();
    let server = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let payload = payload.clone();
            let requested = Arc::clone(&requested_for_server);
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut chunk = [0_u8; 1024];
                loop {
                    let read = match tokio::io::AsyncReadExt::read(&mut socket, &mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(read) => read,
                    };
                    request.extend_from_slice(&chunk[..read]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                let head = String::from_utf8_lossy(&request);
                if let Some(path) = head.split_whitespace().nth(1)
                    && let Ok(mut log) = requested.lock()
                {
                    log.push(path.to_owned());
                }
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, header.as_bytes()).await;
                let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, &payload).await;
                let _ = tokio::io::AsyncWriteExt::shutdown(&mut socket).await;
            });
        }
    });
    let origin = format!("http://{address}");
    let cache = ImageCache::open_loopback_for_test(&temp.app_data().image_cache_dir(), &origin)
        .ok_or("loopback cache should open")?;

    let mut requests = Vec::new();
    for (key, element, config_id, rarity) in [
        ("Amber", "Pyro", "10000021", 4),
        ("Nahida", "Dendro", "10000073", 5),
    ] {
        let entry = data
            .by_good_key(key)
            .ok_or_else(|| format!("missing {key} entry"))?;
        let avatar = crate::item_icon::character_icon_url(&data, entry, Some(config_id))
            .ok_or_else(|| format!("missing {key} avatar"))?;
        for slot in ["normalAttack", "elementalSkill", "elementalBurst"] {
            requests.push((
                json!({
                    "kind": "skill",
                    "key": key,
                    "slot": slot,
                    "element": element,
                    "configId": config_id,
                    "rarity": rarity,
                }),
                avatar.clone(),
            ));
        }
        for index in ["0", "1", "2"] {
            requests.push((
                json!({
                    "kind": "passive",
                    "key": key,
                    "element": element,
                    "configId": config_id,
                    "index": index,
                    "rarity": rarity,
                }),
                avatar.clone(),
            ));
        }
        for index in ["1", "2", "3", "4", "5", "6"] {
            requests.push((
                json!({
                    "kind": "constellation",
                    "key": key,
                    "element": element,
                    "configId": config_id,
                    "index": index,
                    "rarity": rarity,
                }),
                avatar.clone(),
            ));
        }
    }
    for (request, avatar) in &requests {
        let url = crate::icon_bridge::resolve_icon_request(&data, request)
            .map_err(|reason| format!("unresolved old-pack icon request {request}: {reason}"))?;
        assert!(
            crate::item_icon::trusted_https_url(&url).is_some(),
            "{request} => {url}"
        );
        assert_ne!(
            &url, avatar,
            "{request} must use the official ability override"
        );
        assert!(!url.contains("/equip/"), "{request} => {url}");
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(5), cache.load(&url))
            .await
            .map_err(|error| error.to_string())?;
        let path = outcome
            .cached_path()
            .ok_or_else(|| format!("{request} => {url} did not cache"))?;
        assert_eq!(std::fs::read(path).map_err(|error| error.to_string())?, png);
    }
    let recorded = requested
        .lock()
        .map_err(|_| "request log poisoned".to_owned())?
        .clone();
    for (request, avatar) in &requests {
        let url = crate::icon_bridge::resolve_icon_request(&data, request)
            .map_err(|reason| format!("unresolved old-pack icon request {request}: {reason}"))?;
        assert_ne!(&url, avatar);
        let parsed = url::Url::parse(&url).map_err(|error| error.to_string())?;
        assert!(
            recorded.iter().any(|path| path == parsed.path()),
            "loopback server did not receive {url}"
        );
    }
    server.abort();
    Ok(())
}

// Inline projection and icon tests moved out of profile_bridge.rs.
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
    let (captured_at, artifact_entries, artifact_error) = equipped_snapshot(&view);
    let artifacts = artifacts_json(&view, None, captured_at, artifact_entries, artifact_error);
    assert_eq!(artifacts["count"], 2);
    assert_eq!(artifacts["slots"][0]["hasArtifact"], true);
    assert_eq!(artifacts["slots"][0]["mainStatValue"], "4780");
    assert_eq!(artifacts["slots"][0]["substats"][0]["label"], "暴击率");
    assert_eq!(artifacts["slots"][0]["substats"][0]["rolls"], 2);
    assert_eq!(artifacts["setEffects"][0]["setKey"], "BlizzardStrayer");
    let stats = static_stats_json(&view, artifact_entries);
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
    let ready = crate::icon_bridge::icon_outcome_json(crate::image_cache::ImageOutcome::Cached(
        PathBuf::from("C:\\cache\\a.png"),
    ));
    assert_eq!(ready.status, "ready");
    assert!(ready.path.as_deref().is_some());
    assert!(ready.reason.is_none());

    let missing = crate::icon_bridge::icon_missing_json("unresolved");
    assert_eq!(missing.status, "missing");
    assert!(missing.path.is_none());
    assert_eq!(missing.reason.as_deref(), Some("unresolved"));

    let failed =
        crate::icon_bridge::icon_outcome_json(crate::image_cache::ImageOutcome::Unavailable(
            crate::image_cache::ImageFailure::HttpStatus(404),
        ));
    assert_eq!(failed.status, "failed");
    assert!(failed.path.is_none());
    assert_eq!(failed.reason.as_deref(), Some("not_found"));

    let offline = crate::icon_bridge::icon_outcome_json(
        crate::image_cache::ImageOutcome::Unavailable(crate::image_cache::ImageFailure::Offline),
    );
    assert_eq!(offline.reason.as_deref(), Some("offline"));
}

#[test]
fn icon_resolver_keeps_override_and_index_only_constellation_semantics() -> Result<(), String> {
    let data = data()?;
    let character_request = json!({
        "kind": "character",
        "key": "KamisatoAyaka",
        "configId": "10000002",
    });
    let character_url = crate::icon_bridge::resolve_icon_request(&data, &character_request)
        .map_err(str::to_owned)?;
    assert!(character_url.ends_with("/character_icon/UI_AvatarIcon_Ayaka.png"));

    let gacha_request = json!({
        "kind": "gacha",
        "key": "KamisatoAyaka",
        "configId": "10000002",
    });
    let gacha_url =
        crate::icon_bridge::resolve_icon_request(&data, &gacha_request).map_err(str::to_owned)?;
    assert_ne!(gacha_url, character_url);
    assert!(!gacha_url.contains("/character_icon/"));
    assert!(!gacha_url.contains("UI_AvatarIcon_"));
    assert!(!gacha_url.contains("UI_Gacha_AvatarImg_"));
    let traveler_gacha_request = json!({
        "kind": "gacha",
        "key": "Traveler",
        "configId": "10000005",
    });
    assert_eq!(
        crate::icon_bridge::resolve_icon_request(&data, &traveler_gacha_request),
        Err("splash_unavailable"),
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
    let skill_url =
        crate::icon_bridge::resolve_icon_request(&data, &skill_request).map_err(str::to_owned)?;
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
    let constellation_url = crate::icon_bridge::resolve_icon_request(&data, &constellation_request)
        .map_err(str::to_owned)?;
    assert!(crate::item_icon::trusted_https_url(&constellation_url).is_some());
    assert!(!constellation_url.contains("/equip/"));
    Ok(())
}
