use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde::Deserialize;
use std::collections::BTreeMap;

use super::diagnosis::Diagnosis;
use super::store::{Counts, Saved, Saver};
use super::{SYNC_LIMIT, Stop, describe_stop, progress_for};
use crate::achievements;
use crate::capture::{
    game_data::GameData,
    login_keys::DispatchKeys,
    pipeline::{AchievementCapture, Export, Pipeline, Received},
};
use crate::inventory;
use genshin_go_core::local_db::TempDb;
use genshin_go_core::roster;

const FIXTURE: &str = include_str!("../../../../core/src/capture/testdata/recorded_inventory.json");
const GAME_DATA: &[u8] = include_bytes!("../../../../../assets/game-data-v2.json");
const UID: &str = "800000001";

#[derive(Deserialize)]
struct Fixture {
    frames: Vec<String>,
}

fn pipeline() -> Result<Pipeline, Box<dyn std::error::Error>> {
    Ok(Pipeline::new(
        GameData::parse(GAME_DATA)?,
        &DispatchKeys::load(None)?,
    ))
}

fn frames() -> Result<Vec<Vec<u8>>, Box<dyn std::error::Error>> {
    let fixture: Fixture = serde_json::from_str(FIXTURE)?;
    Ok(fixture
        .frames
        .iter()
        .map(|frame| BASE64_STANDARD.decode(frame.as_bytes()))
        .collect::<Result<_, _>>()?)
}

fn replay(pipeline: &mut Pipeline, saver: &mut Saver) -> Result<Saved, Box<dyn std::error::Error>> {
    let mut total = Saved::default();
    for frame in frames()? {
        pipeline.receive_frame(frame)?;
        if let Some(uid) = pipeline.uid() {
            let step = saver.save(&pipeline.export(), pipeline.received(), &uid.to_string())?;
            total.changes.roster |= step.changes.roster;
            total.changes.inventory |= step.changes.inventory;
            total.changes.achievements |= step.changes.achievements;
        }
    }
    Ok(total)
}

#[test]
fn sync_timeout_is_five_minutes() {
    assert_eq!(SYNC_LIMIT, std::time::Duration::from_secs(300));
}

#[test]
fn maps_received_categories_to_the_home_sync_progress_projection() {
    let progress = progress_for(
        Some(800_000_001),
        Received {
            items: true,
            characters: false,
            achievements: true,
        },
    );
    assert!(progress.uid);
    assert!(!progress.roster);
    assert!(progress.inventory);
    assert!(progress.achievements);
    let empty = progress_for(
        None,
        Received {
            items: false,
            characters: false,
            achievements: false,
        },
    );
    assert!(!empty.uid && !empty.roster && !empty.inventory && !empty.achievements);
}

#[test]
fn bundled_tables_resolve_dendro_main_props_without_missing_warnings()
-> Result<(), Box<dyn std::error::Error>> {
    let data = GameData::parse(GAME_DATA)?;
    let mut resolver = data.resolver();
    assert_eq!(resolver.main_prop(15_014), Some("dendro_dmg_"));
    assert_eq!(resolver.main_prop(50_900), Some("dendro_dmg_"));
    assert!(resolver.warnings().is_empty(), "{:?}", resolver.warnings());
    Ok(())
}

fn partial_diagnosis() -> Diagnosis {
    Diagnosis::new(
        9,
        3,
        1,
        Some(800_000_001),
        Received {
            items: true,
            ..Received::default()
        },
        Some("内置抓包辅助进程已退出".to_owned()),
    )
}

const PARTIAL_COUNTS: Counts = Counts {
    characters: 3,
    weapons: 5,
    artifacts: 0,
    achievements: 0,
};

#[test]
fn timeout_message_keeps_partial_results_without_leaking_diagnostics() {
    let notice = describe_stop(
        &Stop::TimedOut,
        "已同步 UID 800000001：角色 3，武器 5，圣遗物 0，成就 0",
        &partial_diagnosis(),
        PARTIAL_COUNTS,
        false,
        None,
    );
    let message = notice.message();
    assert!(message.contains("等待内置抓包数据超时（300 秒）"));
    assert!(message.contains("部分结果：已保存 角色、武器"));
    assert!(message.contains("请确认游戏已登录并保持运行"));
    assert!(!message.contains("阶段 "));
    assert!(!message.contains("帧 "));
    assert!(!message.contains("最近传输错误"));
}

#[test]
fn cancel_and_game_exit_report_incomplete_categories() {
    for stop in [Stop::Cancelled, Stop::GameExited] {
        let notice = describe_stop(
            &stop,
            "已同步 UID 800000001：角色 3，武器 5，圣遗物 0，成就 0",
            &partial_diagnosis(),
            PARTIAL_COUNTS,
            false,
            None,
        );
        assert!(
            notice
                .message()
                .contains("部分结果：已保存 角色、武器，圣遗物、成就尚未收齐")
        );
    }
}

#[test]
fn recorded_login_saves_all_four_categories_into_the_existing_stores()
-> Result<(), Box<dyn std::error::Error>> {
    let db = TempDb::open("genshin-go-capture-sync")?;
    let mut pipeline = pipeline()?;
    let mut saver = Saver::new((*db).clone(), 1_700_000_000_000);
    let written = replay(&mut pipeline, &mut saver)?;

    assert_eq!(pipeline.uid(), Some(800_000_001));
    assert!(written.changes.roster && written.changes.inventory && written.changes.achievements);
    assert_eq!(
        (
            saver.counts().characters,
            saver.counts().weapons,
            saver.counts().artifacts,
            saver.counts().achievements
        ),
        (3, 5, 5, 3)
    );

    let profile = db.load_profile()?;
    assert_eq!(profile.active_uid.as_deref(), Some(UID));
    assert!(profile.uids.iter().any(|uid| uid == UID));

    let saved_roster = roster::load(&db, UID)?.ok_or("missing saved roster")?;
    assert_eq!(saved_roster.characters.len(), 3);
    assert_eq!(saved_roster.characters[0].key, "Jean");

    let snapshots = inventory::list_snapshots(&db, UID)?;
    let latest = snapshots.first().ok_or("missing latest snapshot")?;
    assert_eq!(latest.coverage, 7);
    let stored = inventory::read_snapshot(&db, UID, latest.id)?;
    assert_eq!(stored.weapons.len(), 5);
    assert_eq!(stored.artifacts.len(), 5);
    assert_eq!(stored.artifacts[0].main_stat_key, "hp_");
    assert_eq!(stored.artifacts[1].main_stat_key, "hp");
    assert_eq!(stored.artifacts[2].main_stat_key, "electro_dmg_");
    assert_eq!(stored.artifacts[0].set_key, "DeepwoodMemories");
    assert_eq!(stored.weapons[4].key, "AquilaFavonia");
    assert_eq!(
        stored.materials,
        BTreeMap::from([
            ("BlackBronzeHorn".to_owned(), 9),
            ("BlackCrystalHorn".to_owned(), 6),
            ("GloomyStatuette".to_owned(), 4),
            ("HeavyHorn".to_owned(), 14),
            ("Mora".to_owned(), 105_000),
            ("Primogem".to_owned(), 19_200),
        ])
    );
    let overview = db.load_uid_overview_metrics(UID)?;
    assert_eq!(overview.primogem, Some(19_200));
    assert_eq!(overview.primogem_delta, None);
    let first_substat = stored.artifacts[0]
        .substats
        .first()
        .ok_or("missing artifact substat")?;
    assert!(
        first_substat
            .initial_value
            .is_some_and(|value| (value - 1.2).abs() < 1e-9)
    );
    assert_eq!(first_substat.rolls.len(), 3);
    assert_eq!(stored.artifacts[0].unactivated_substats.len(), 1);
    assert_eq!(stored.artifacts[0].unactivated_substats[0].key, "atk");
    Ok(())
}

#[test]
fn a_later_weapons_only_batch_keeps_the_previous_artifacts()
-> Result<(), Box<dyn std::error::Error>> {
    let db = TempDb::open("genshin-go-capture-partial")?;
    let mut pipeline = pipeline()?;
    let mut saver = Saver::new((*db).clone(), 1_700_000_000_000);
    replay(&mut pipeline, &mut saver)?;
    let initial_artifacts = inventory::list_snapshots(&db, UID)?
        .into_iter()
        .find(|header| header.coverage & 2 != 0)
        .ok_or("missing initial artifacts header")?;
    assert_eq!(
        inventory::read_snapshot(&db, UID, initial_artifacts.id)?
            .artifacts
            .len(),
        5
    );

    // A new login session whose first item batch carries weapons only must not
    // clear the artifacts saved by the previous session.
    for frame in frames()?.into_iter().take(4) {
        pipeline.receive_frame(frame)?;
        if let Some(uid) = pipeline.uid() {
            saver.save(&pipeline.export(), pipeline.received(), &uid.to_string())?;
        }
    }
    let snapshots = inventory::list_snapshots(&db, UID)?;
    let latest = snapshots.first().ok_or("missing latest snapshot")?;
    assert_eq!(latest.coverage, 5);
    let latest_inventory = inventory::read_snapshot(&db, UID, latest.id)?;
    assert_eq!(latest_inventory.weapons.len(), 5);
    assert_eq!(latest_inventory.artifacts, Vec::new());

    let kept_artifacts = snapshots
        .iter()
        .find(|header| header.coverage & 2 != 0)
        .ok_or("missing preserved artifacts header")?;
    assert_eq!(
        inventory::read_snapshot(&db, UID, kept_artifacts.id)?
            .artifacts
            .len(),
        5
    );
    Ok(())
}

#[test]
fn saving_the_same_capture_again_writes_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let db = TempDb::open("genshin-go-capture-sync-repeat")?;
    let mut pipeline = pipeline()?;
    let mut saver = Saver::new((*db).clone(), 1_700_000_000_000);
    replay(&mut pipeline, &mut saver)?;
    let snapshots = inventory::list_snapshots(&db, UID)?.len();

    let written = saver.save(&pipeline.export(), pipeline.received(), UID)?;
    assert!(!written.changes.roster);
    assert!(!written.changes.inventory);
    assert!(!written.changes.achievements);
    assert!(written.profile.is_none());
    assert_eq!(inventory::list_snapshots(&db, UID)?.len(), snapshots);
    Ok(())
}

#[test]
fn partial_achievement_capture_keeps_existing_marks_and_completion_time()
-> Result<(), Box<dyn std::error::Error>> {
    let db = TempDb::open("genshin-go-capture-achievements")?;
    db.select_uid(UID, true)?;
    let manual = format!(
        r#"{{
            "info": {{
                "uiaf_version": "v1.1",
                "export_app": "Genshin-Go",
                "uid": "{UID}",
                "genshin_go_completion_sources": {{ "83009": "manual" }}
            }},
            "list": [{{ "id": 83009, "current": 0, "status": 2, "timestamp": 1600963200 }}]
        }}"#
    );
    let archive = achievements::archive::Archive::parse(manual.as_bytes())?;
    let preview = achievements::store::preview(&db, UID, &archive)?;
    achievements::store::import(&db, &preview)?;

    let (_, added) = achievements::store::save_captured_completions(&db, UID, &[83_009, 80_001])?;
    assert_eq!(added, 1);
    let records = achievements::store::records(&db, UID)?;
    assert_eq!(records.len(), 2);
    let kept = records
        .iter()
        .find(|record| record.id() == 83_009)
        .ok_or("manual mark missing")?;
    let kept_details = kept.completion_details().ok_or("missing kept details")?;
    assert!(kept_details.contains("2020-09-25 00:00:00 (UTC+8)"));
    assert!(kept_details.contains("来源：手动标记"));

    let captured = records
        .iter()
        .find(|record| record.id() == 80_001)
        .ok_or("captured mark missing")?;
    let captured_details = captured
        .completion_details()
        .ok_or("missing captured details")?;
    assert!(captured_details.contains("完成时间未知"));
    assert!(captured_details.contains("来源：内置抓包"));

    let (_, added) = achievements::store::save_captured_completions(&db, UID, &[83_009, 80_001])?;
    assert_eq!(added, 0);
    assert_eq!(achievements::store::records(&db, UID)?.len(), 2);
    Ok(())
}

fn achievement_export(completed: &[u32], complete: bool, scan: u64) -> Export {
    Export {
        format: "GOOD",
        version: 3,
        source: "Genshin-Go",
        metadata: None,
        characters: Vec::new(),
        weapons: Vec::new(),
        artifacts: Vec::new(),
        materials: BTreeMap::new(),
        achievements: completed.to_vec(),
        achievement_capture: AchievementCapture { complete, scan },
        warnings: Vec::new(),
    }
}

fn is_completed(db: &TempDb, id: u32) -> Result<bool, Box<dyn std::error::Error>> {
    Ok(achievements::store::records(db, UID)?
        .into_iter()
        .any(|record| record.id() == id && record.completed()))
}

#[test]
fn a_new_complete_scan_corrects_manual_edits_but_a_repeated_save_does_not()
-> Result<(), Box<dyn std::error::Error>> {
    let db = TempDb::open("genshin-go-capture-complete-scan")?;
    let mut saver = Saver::new((*db).clone(), 1_700_000_000_000);
    let received = Received {
        achievements: true,
        ..Received::default()
    };
    let first = achievement_export(&[80_001, 80_002], true, 1);
    saver.save(&first, received, UID)?;

    achievements::store::set_completion(&db, UID, 80_001, false)?;
    let repeated = saver.save(&first, received, UID)?;
    assert!(!repeated.changes.achievements);
    assert!(!is_completed(&db, 80_001)?);

    let second = achievement_export(&[80_001, 80_002], true, 2);
    let fresh = saver.save(&second, received, UID)?;
    assert!(fresh.changes.achievements);
    assert!(is_completed(&db, 80_001)?);
    Ok(())
}

#[test]
fn a_partial_batch_after_a_complete_scan_keeps_manual_edits()
-> Result<(), Box<dyn std::error::Error>> {
    let db = TempDb::open("genshin-go-capture-complete-partial")?;
    let mut saver = Saver::new((*db).clone(), 1_700_000_000_000);
    let received = Received {
        achievements: true,
        ..Received::default()
    };
    saver.save(
        &achievement_export(&[80_001, 80_002], true, 1),
        received,
        UID,
    )?;
    achievements::store::set_completion(&db, UID, 80_001, false)?;

    let partial = achievement_export(&[80_001, 80_002, 80_003], false, 1);
    let step = saver.save(&partial, received, UID)?;
    assert!(step.changes.achievements);
    assert!(!is_completed(&db, 80_001)?);
    assert!(is_completed(&db, 80_003)?);
    Ok(())
}
