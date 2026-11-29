use super::*;
use crate::accounts::Authorization;
use crate::local_db::{ArchiveBucket, TempDb};
use serde_json::{Value, json};

const UID: &str = "123450020";
const EMPTY_UID: &str = "123450021";
const EXPECTED_FILE: &str = "seed.json";

fn wish(id: &str, item_id: &str) -> Value {
    json!({
        "id": id, "item_id": item_id, "time": "2025-10-09 08:00:00",
        "gacha_type": "400", "uigf_gacha_type": "301", "rank_type": "5"
    })
}

fn progress(status: u8, current: u32, timestamp: i64) -> Value {
    json!({ "id": 80001, "status": status, "current": current, "timestamp": timestamp })
}

fn write_seed(path: &Path, wishes: &[Value], achievements: &[Value]) -> std::io::Result<()> {
    fs::write(
        path,
        json!({
            "format": "genshin-go-backup", "version": 1,
            "uids": [{"uid": UID, "wishes": wishes, "achievements": achievements}]
        })
        .to_string(),
    )
}

fn contents(file: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}

#[test]
fn migrates_all_uid_spaces_and_records_between_databases_without_authorization()
-> Result<(), Box<dyn std::error::Error>> {
    let original = TempDb::open("genshin-go-backup-original")?;
    let migrated = TempDb::open("genshin-go-backup-migrated")?;
    let archive = original.app_data().root().join(EXPECTED_FILE);
    let wishes = [wish("1000000000000000001", "10000002")];
    let achievements = [progress(3, 30, 1_760_000_000)];
    let growth = json!({
        "characters": {"10000021": {
            "current": {"level": 1, "phase": 0, "talents": [1, 1, 1]},
            "target": {"level": 2, "phase": 0, "talents": [1, 1, 1]}
        }},
        "weapons": {"13301": {
            "current": {"level": 1, "phase": 0}, "target": {"level": 3, "phase": 0}
        }},
        "stock": {"104001": 1}
    });
    let inventory = json!([{
        "captured_at": "2026-10-10T07:50:00+08:00",
        "source": "Inventory_Kamera",
        "good_version": 2,
        "inventory": {
            "weapons": [{"key":"HuntersBow","level":1,"ascension":0,"refinement":1,"location":"","lock":false,"id":0}],
            "artifacts": [],
            "materials": {"SlimeCondensate": 3}
        }
    }]);
    let empty_growth = json!({"characters": {}, "weapons": {}, "stock": {}});
    let expected = json!({
        "format": "genshin-go-backup", "version": 2,
        "uids": [
            {"uid": UID, "wishes": wishes, "achievements": achievements, "growth": growth, "inventory": inventory},
            {"uid": EMPTY_UID, "wishes": [], "achievements": [], "growth": empty_growth, "inventory": []}
        ]
    });
    let mut seed = expected.clone();
    seed["uids"] = json!([seed["uids"][0]]);
    fs::write(&archive, serde_json::to_vec(&seed)?)?;
    restore(&original, &preview(&original, &archive)?, &Choices::new())?;
    original.select_uid(EMPTY_UID, true)?;
    let original_profile = original.save_authorization(
        Authorization {
            account_id: "98765".into(),
            cookie_header: "fixture-passport-cookie".into(),
            community_cookie: Some("fixture-community-cookie".into()),
        },
        UID,
        None,
    )?;
    assert!(original_profile.account.is_some());

    let archive = export(&original)?;
    assert_eq!(contents(&archive)?, expected);
    let pending = preview(&migrated, &archive)?;
    assert!(migrated.load_profile()? == Profile::default());
    let outcome = restore(&migrated, &pending, &Choices::new())?;
    assert!(outcome.changes.wishes);
    assert!(outcome.changes.achievements);
    assert!(outcome.changes.inventory);
    assert!(outcome.changes.growth);
    assert!(!outcome.changes.roster);
    let before = outcome.backup;
    assert_eq!(contents(&before)?["uids"], json!([]));
    let profile = migrated.load_profile()?;
    assert_eq!(profile.uids, [UID, EMPTY_UID]);
    assert_eq!(profile.active_uid.as_deref(), Some(UID));
    assert!(profile.account.is_none());
    assert_eq!(contents(&export(&migrated)?)?, expected);
    assert!(!preview(&migrated, &archive)?.has_changes(&Choices::new()));

    let legacy = original.app_data().root().join("version-1.json");
    write_seed(&legacy, &[], &[progress(3, 40, 1_760_000_000)])?;
    let outcome = restore(&migrated, &preview(&migrated, &legacy)?, &Choices::new())?;
    assert!(outcome.changes.achievements);
    assert!(!outcome.changes.wishes);
    assert!(!outcome.changes.inventory);
    assert!(!outcome.changes.growth);
    assert!(!outcome.changes.roster);
    let before_legacy = outcome.backup;
    assert_eq!(contents(&before_legacy)?, expected);
    let after_legacy = contents(&export(&migrated)?)?;
    assert_eq!(after_legacy["uids"][0]["achievements"][0]["current"], 40);
    assert_eq!(after_legacy["uids"][0]["growth"], growth);
    assert_eq!(after_legacy["uids"][0]["inventory"], inventory);
    Ok(())
}

#[test]
fn merges_records_only_after_a_current_preview_and_successful_backup()
-> Result<(), Box<dyn std::error::Error>> {
    let target = TempDb::open("genshin-go-backup-merge")?;
    let archive = target.app_data().root().join(EXPECTED_FILE);
    let saved_wish = wish("10", "10000002");
    let saved_progress = progress(2, 30, 1_760_000_000);
    write_seed(
        &archive,
        std::slice::from_ref(&saved_wish),
        std::slice::from_ref(&saved_progress),
    )?;
    restore(&target, &preview(&target, &archive)?, &Choices::new())?;

    let additions = wish("11", "11401");
    write_seed(
        &archive,
        &[wish("10", "10000003"), additions.clone()],
        &[progress(3, 12, 1_760_000_100)],
    )?;
    let stale = preview(&target, &archive)?;
    assert_eq!(
        stale.entries[0].summaries().take(2).collect::<Vec<_>>(),
        [
            format!("UID {UID} · 祈愿新增 1，重复 0，冲突 1"),
            format!("UID {UID} · 成就新增 0，更新 1，重复 0，冲突 1"),
        ]
    );
    let another_archive = target.app_data().root().join("another.json");
    write_seed(&another_archive, &[], &[progress(2, 40, 1_760_000_050)])?;
    restore(
        &target,
        &preview(&target, &another_archive)?,
        &Choices::new(),
    )?;
    assert_eq!(
        restore(&target, &stale, &Choices::new()).err().as_deref(),
        Some("本机 UID 记录已变更，请重新预览")
    );

    let pending = preview(&target, &archive)?;
    let blocked = target.app_data().bucket_dir(ArchiveBucket::UidBackups);
    let backup_dir = target.app_data().root().join("saved-backups");
    fs::rename(&blocked, &backup_dir)?;
    fs::write(&blocked, [])?;
    assert!(
        restore(&target, &pending, &Choices::new())
            .err()
            .is_some_and(|error| error.starts_with("恢复前备份失败："))
    );
    fs::remove_file(&blocked)?;
    fs::rename(backup_dir, blocked)?;

    let outcome = restore(&target, &pending, &Choices::new())?;
    let before = outcome.backup;
    assert_eq!(contents(&before)?["uids"][0]["wishes"], json!([saved_wish]));
    assert_eq!(
        contents(&before)?["uids"][0]["achievements"],
        json!([progress(2, 40, 1_760_000_000)])
    );
    let merged = contents(&export(&target)?)?;
    assert_eq!(merged["uids"][0]["wishes"], json!([additions, saved_wish]));
    assert_eq!(
        merged["uids"][0]["achievements"],
        json!([progress(3, 40, 1_760_000_000)])
    );
    Ok(())
}

#[test]
fn rejects_malformed_or_unsupported_backup_files() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::open("genshin-go-backup-malformed")?;
    let archive = temp.app_data().root().join(EXPECTED_FILE);
    write_seed(&archive, &[], &[json!([80001, 1, 3, 1])])?;
    assert!(
        Backup::read(&archive)
            .err()
            .is_some_and(|error| error.starts_with("整体备份格式无效："))
    );

    let mut unsupported = contents(&archive)?;
    unsupported["version"] = json!(3);
    unsupported["uids"][0]["achievements"] = json!([]);
    fs::write(&archive, serde_json::to_vec(&unsupported)?)?;
    assert_eq!(
        Backup::read(&archive).err().as_deref(),
        Some("不支持整体备份版本 3")
    );

    let standard = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/uiaf-v1.1.json");
    assert!(
        Backup::read(&standard)
            .err()
            .is_some_and(|error| error.starts_with("整体备份格式无效："))
    );
    Ok(())
}
