//! Shared database and filesystem fixtures for workbench UI tests.

use crate::{
    accounts::Authorization,
    game_sign_in::{GameSignInRecord, GameSignInStatus},
    local_db::LocalDb,
    profile::VerifiedAccount,
};
use std::{collections::BTreeMap, path::Path, path::PathBuf};

use super::page_harness::{SAMPLE_DAY, SAMPLE_WALL};

pub(crate) fn seed_layout_plugins(plugins_dir: &Path) -> Result<(), String> {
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

pub(crate) fn seed_injection_enabled(db: &LocalDb) -> Result<(), String> {
    std::fs::write(
        db.app_data().legacy_plugin_state_path(),
        r#"{"version":1,"injection_enabled":true,"plugins":{}}"#,
    )
    .map_err(|error| error.to_string())
}

pub(crate) fn seed_detail_roster(db: &LocalDb) -> Result<(), String> {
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

pub(crate) fn seed_sign_in_account(db: &LocalDb) -> Result<VerifiedAccount, String> {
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

pub(crate) fn seed_game_sign_in_record(
    db: &LocalDb,
    account: &VerifiedAccount,
) -> Result<(), String> {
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
pub(crate) fn seed_filled_workbench(db: &LocalDb) -> Result<VerifiedAccount, String> {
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
    seed_filled_inventory_snapshots(db, UID)?;
    db.save_account_profile_cache(&genshin_go_core::model::AccountProfileCache {
        uid: UID.into(),
        nickname: Some("旅行者".into()),
        region_name: Some("天空岛".into()),
        avatar_url: None,
        adventure_rank: Some(60),
        active_days: Some(820),
        achievement_number: Some(1280),
        avatar_number: Some(68),
        full_fetter_avatar_num: Some(26),
        spiral_abyss: Some("12-3".into()),
        role_combat_round: Some(10),
        updated_at: SAMPLE_WALL,
    })?;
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

fn seed_filled_inventory_snapshots(db: &LocalDb, uid: &str) -> Result<(), String> {
    let earlier_inventory = crate::inventory::archive::Inventory {
        weapons: vec![crate::inventory::archive::Weapon {
            key: "DullBlade".into(),
            level: 20,
            ascension: 1,
            refinement: 1,
            location: None,
            lock: Some(false),
            extra: BTreeMap::default(),
        }],
        artifacts: vec![
            crate::inventory::archive::Artifact {
                rarity: 4,
                ..preset_artifact("Instructor", "flower", 16, "hp", None, &[])
            },
            crate::inventory::archive::Artifact {
                rarity: 4,
                ..preset_artifact("Instructor", "plume", 16, "atk", None, &[])
            },
            crate::inventory::archive::Artifact {
                rarity: 3,
                ..preset_artifact("Adventurer", "sands", 12, "hp", None, &[])
            },
        ],
        materials: BTreeMap::from([("Mora".into(), 8_690_000)]),
    };
    crate::inventory::save_captured_inventory(db, uid, &earlier_inventory, 1_759_999_000_000)?;
    let inventory = crate::inventory::archive::Inventory {
        weapons: vec![
            crate::inventory::archive::Weapon {
                key: "DullBlade".into(),
                level: 20,
                ascension: 1,
                refinement: 1,
                location: None,
                lock: Some(false),
                extra: BTreeMap::default(),
            },
            crate::inventory::archive::Weapon {
                key: "AquilaFavonia".into(),
                level: 90,
                ascension: 6,
                refinement: 1,
                location: Some("Traveler".into()),
                lock: Some(true),
                extra: BTreeMap::default(),
            },
        ],
        artifacts: vec![
            preset_artifact(
                "GladiatorsFinale",
                "flower",
                20,
                "hp",
                Some("Traveler"),
                &[],
            ),
            crate::inventory::archive::Artifact {
                rarity: 4,
                ..preset_artifact("Instructor", "flower", 16, "hp", None, &[])
            },
            crate::inventory::archive::Artifact {
                rarity: 3,
                ..preset_artifact("Adventurer", "sands", 12, "hp", None, &[])
            },
        ],
        materials: BTreeMap::from([("Mora".into(), 7_000_000)]),
    };
    crate::inventory::save_captured_inventory(db, uid, &inventory, 1_760_000_000_000)?;
    Ok(())
}

pub(crate) fn preset_artifact(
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
                extra: BTreeMap::default(),
            })
            .collect(),
        unactivated_substats: Vec::new(),
        location: location.map(str::to_owned),
        lock: Some(false),
        extra: BTreeMap::default(),
    }
}

pub(crate) fn preset_character(guid: &str, element: &str) -> crate::roster::Character {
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
pub(crate) fn write_good_materials_fixture(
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
pub(crate) fn backup_paths_from_message(message: &str) -> Vec<PathBuf> {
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
