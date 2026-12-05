use base64::{Engine as _, prelude::BASE64_STANDARD};
use rusqlite::params;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

use super::diagnosis::Diagnosis;
use super::store::{Counts, Saved, Saver};
use super::{SYNC_LIMIT, Stop, describe_stop};
use crate::capture::{
    game_data::GameData,
    login_keys::DispatchKeys,
    pipeline::{AchievementCapture, Export, Pipeline, Received},
};
use crate::local_db::TempDb;

const FIXTURE: &str = include_str!("../testdata/recorded_inventory.json");
const GAME_DATA: &str = include_str!("../../../assets/game-data.json");
const UID: &str = "800000001";

#[derive(Deserialize)]
struct Fixture {
    frames: Vec<String>,
}

fn pipeline() -> Result<Pipeline, Box<dyn std::error::Error>> {
    let data: GameData = serde_json::from_str(GAME_DATA)?;
    Ok(Pipeline::new(
        data,
        BTreeMap::from([(202, "Mora".to_owned())]),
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
fn timeout_message_keeps_partial_results_and_the_full_diagnosis() {
    let message = describe_stop(
        Stop::TimedOut,
        "已同步 UID 800000001：角色 3，武器 5，圣遗物 0，成就 0",
        &partial_diagnosis(),
        PARTIAL_COUNTS,
        false,
        None,
    );
    assert!(message.contains("等待内置抓包数据超时（300 秒）"));
    assert!(message.contains("部分结果：已保存 角色、武器"));
    assert!(message.contains("阶段 数据未齐"));
    assert!(message.contains("帧 9，解密命令 3，握手 1，UID 800000001"));
    assert!(message.contains("角色 3、武器 5、圣遗物 0、成就 0"));
    assert!(message.contains("最近传输错误：内置抓包辅助进程已退出"));
}

#[test]
fn cancel_and_game_exit_report_incomplete_categories() {
    for stop in [Stop::Cancelled, Stop::GameExited] {
        let message = describe_stop(
            stop,
            "已同步 UID 800000001：角色 3，武器 5，圣遗物 0，成就 0",
            &partial_diagnosis(),
            PARTIAL_COUNTS,
            false,
            None,
        );
        assert!(message.contains("部分结果：已保存 角色、武器，圣遗物、成就尚未收齐"));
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

    let characters = stored_characters(&db)?;
    assert_eq!(characters.as_array().map(Vec::len), Some(3));
    assert_eq!(characters[0]["key"], "Jean");

    let (weapons, artifacts, coverage, source) = latest_snapshot(&db)?;
    assert_eq!(weapons.as_array().map(Vec::len), Some(5));
    assert_eq!(artifacts.as_array().map(Vec::len), Some(5));
    assert_eq!(coverage, 3);
    assert_eq!(source, "Genshin-Go");
    Ok(())
}

#[test]
fn a_later_weapons_only_batch_keeps_the_previous_artifacts()
-> Result<(), Box<dyn std::error::Error>> {
    let db = TempDb::open("genshin-go-capture-partial")?;
    let mut pipeline = pipeline()?;
    let mut saver = Saver::new((*db).clone(), 1_700_000_000_000);
    replay(&mut pipeline, &mut saver)?;
    assert_eq!(
        latest_category_snapshot(&db, 2)?.0.as_array().map(Vec::len),
        Some(5)
    );

    // A new login session whose first item batch carries weapons only must not
    // clear the artifacts saved by the previous session.
    for frame in frames()?.into_iter().take(4) {
        pipeline.receive_frame(frame)?;
        if let Some(uid) = pipeline.uid() {
            saver.save(&pipeline.export(), pipeline.received(), &uid.to_string())?;
        }
    }
    let (weapons, artifacts, coverage, _) = latest_snapshot(&db)?;
    assert_eq!(weapons.as_array().map(Vec::len), Some(5));
    assert_eq!(coverage, 1);
    assert_eq!(artifacts.as_array().map(Vec::len), Some(0));
    assert_eq!(
        latest_category_snapshot(&db, 2)?.0.as_array().map(Vec::len),
        Some(5)
    );
    Ok(())
}

#[test]
fn saving_the_same_capture_again_writes_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let db = TempDb::open("genshin-go-capture-sync-repeat")?;
    let mut pipeline = pipeline()?;
    let mut saver = Saver::new((*db).clone(), 1_700_000_000_000);
    replay(&mut pipeline, &mut saver)?;
    let snapshots = snapshot_count(&db)?;

    let written = saver.save(&pipeline.export(), pipeline.received(), UID)?;
    assert!(!written.changes.roster);
    assert!(!written.changes.inventory);
    assert!(!written.changes.achievements);
    assert!(written.profile.is_none());
    assert_eq!(snapshot_count(&db)?, snapshots);
    Ok(())
}

#[test]
fn partial_achievement_capture_keeps_existing_marks_and_completion_time()
-> Result<(), Box<dyn std::error::Error>> {
    let db = TempDb::open("genshin-go-capture-achievements")?;
    let manual = r#"{"id":83009,"current":0,"status":2,"timestamp":1600963200,"completion_source":"manual"}"#;
    db.write(|tx| {
        tx.ensure_uid_space(UID)?;
        tx.execute(
            "INSERT INTO achievement_records (uid, achievement_id, record_json) VALUES (?1, ?2, ?3)",
            params![UID, 83_009, manual],
        )?;
        Ok(())
    })?;

    let (_, added) =
        crate::achievements::store::save_captured_completions(&db, UID, &[83_009, 80_001])?;
    assert_eq!(added, 1);
    let records = stored_achievements(&db)?;
    assert_eq!(records.len(), 2);
    let kept = records
        .iter()
        .find(|json| json["id"] == 83_009)
        .ok_or("manual mark missing")?;
    assert_eq!(kept["timestamp"].as_i64(), Some(1_600_963_200));
    assert_eq!(kept["completion_source"], "manual");
    let captured = records
        .iter()
        .find(|json| json["id"] == 80_001)
        .ok_or("captured mark missing")?;
    assert_eq!(captured["completion_source"], "capture");

    let (_, added) =
        crate::achievements::store::save_captured_completions(&db, UID, &[83_009, 80_001])?;
    assert_eq!(added, 0);
    assert_eq!(stored_achievements(&db)?.len(), 2);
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

    set_status(&db, 80_001, 1)?;
    let repeated = saver.save(&first, received, UID)?;
    assert!(!repeated.changes.achievements);
    assert!(!completed(&db, 80_001)?);

    let second = achievement_export(&[80_001, 80_002], true, 2);
    let fresh = saver.save(&second, received, UID)?;
    assert!(fresh.changes.achievements);
    assert!(completed(&db, 80_001)?);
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
    set_status(&db, 80_001, 1)?;

    let partial = achievement_export(&[80_001, 80_002, 80_003], false, 1);
    let step = saver.save(&partial, received, UID)?;
    assert!(step.changes.achievements);
    assert!(!completed(&db, 80_001)?);
    assert!(completed(&db, 80_003)?);
    Ok(())
}

fn set_status(db: &TempDb, id: u32, status: u8) -> Result<(), Box<dyn std::error::Error>> {
    let json = format!(r#"{{"id":{id},"current":0,"status":{status},"timestamp":253402271999}}"#);
    db.write(|tx| {
        tx.execute(
            "UPDATE achievement_records SET record_json = ?1 WHERE uid = ?2 AND achievement_id = ?3",
            params![json, UID, id],
        )?;
        Ok(())
    })?;
    Ok(())
}

fn completed(db: &TempDb, id: u32) -> Result<bool, Box<dyn std::error::Error>> {
    Ok(stored_achievements(db)?
        .iter()
        .find(|json| json["id"].as_u64() == Some(u64::from(id)))
        .is_some_and(|json| json["status"].as_u64().is_some_and(|status| status >= 2)))
}

fn stored_characters(db: &TempDb) -> Result<Value, Box<dyn std::error::Error>> {
    let json: String = db.read(|tx| {
        tx.query_row(
            "SELECT characters FROM owned_characters WHERE uid = ?1",
            [UID],
            |row| row.get(0),
        )
    })?;
    Ok(serde_json::from_str(&json)?)
}

fn latest_snapshot(db: &TempDb) -> Result<(Value, Value, u8, String), Box<dyn std::error::Error>> {
    let (weapons, artifacts, coverage, source): (String, String, u8, String) = db.read(|tx| {
        tx.query_row(
            "SELECT weapons_json, artifacts_json, coverage, source FROM inventory_snapshots
             WHERE uid = ?1 ORDER BY captured_nanos DESC LIMIT 1",
            [UID],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, u8>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
    })?;
    Ok((
        serde_json::from_str(&weapons)?,
        serde_json::from_str(&artifacts)?,
        coverage,
        source,
    ))
}

/// Returns the weapons or artifacts JSON of the latest snapshot that covers `bit`.
fn latest_category_snapshot(
    db: &TempDb,
    bit: u8,
) -> Result<(Value, String), Box<dyn std::error::Error>> {
    let (weapons, artifacts, captured_at): (String, String, String) = db.read(|tx| {
        tx.query_row(
            "SELECT weapons_json, artifacts_json, captured_at FROM inventory_snapshots
             WHERE uid = ?1 AND (coverage & ?2) <> 0 ORDER BY captured_nanos DESC LIMIT 1",
            params![UID, bit],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
    })?;
    let json = if bit & 2 != 0 { artifacts } else { weapons };
    Ok((serde_json::from_str(&json)?, captured_at))
}

fn snapshot_count(db: &TempDb) -> Result<u32, Box<dyn std::error::Error>> {
    Ok(db.read(|tx| {
        tx.query_row(
            "SELECT COUNT(*) FROM inventory_snapshots WHERE uid = ?1",
            [UID],
            |row| row.get(0),
        )
    })?)
}

fn stored_achievements(db: &TempDb) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let rows: Vec<String> = db.read(|tx| {
        tx.query_vec(
            "SELECT record_json FROM achievement_records WHERE uid = ?1 ORDER BY achievement_id",
            [UID],
            |row| row.get(0),
        )
    })?;
    Ok(rows
        .into_iter()
        .map(|json| serde_json::from_str(&json))
        .collect::<Result<_, _>>()?)
}
