//! Seeds an isolated temporary `AppDataDir` with realistic game-launcher state
//! for visual screenshot reviews (`./scripts/capture-ui.ps1 -Seeded`).

use artifact_engine::{
    AllocationPolicy, ArtifactScenario, ArtifactSetKey, BuildTarget, EquipmentPolicy,
    MainStatWeight, ScenarioPolicy, SetConstraint, StatKey,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use genshin_go_core::{
    achievements, artifact as artifact_store,
    inventory::{
        self,
        archive::{Artifact, Inventory, Substat, Weapon},
    },
    local_db::{AppDataDir, LocalDb},
    model::{
        AccountProfileCache, Authorization, DailyNoteExpedition, DailyNoteLixing,
        DailyNoteProgress, DailyNoteSnapshot, DailyNoteTransformer, GameSignInRecord,
        GameSignInStatus,
    },
    roster::{self, Character, Talent},
    settings::Settings,
    wishes,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const SEED_UID: &str = "123450541";

fn main() -> Result<(), String> {
    let target_dir = std::env::args()
        .nth(1)
        .ok_or_else(|| "usage: seed_ui_fixture <target_dir>".to_owned())?;
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let app_data = AppDataDir::new(target_dir)?;

    let fake_game_dir = app_data.root().join("fake-game");
    fs::create_dir_all(fake_game_dir.join("YuanShen_Data")).map_err(|error| error.to_string())?;
    fs::write(fake_game_dir.join("YuanShen.exe"), b"fixture").map_err(|error| error.to_string())?;
    fs::write(
        fake_game_dir.join("config.ini"),
        "[General]\r\nchannel=1\r\nsub_channel=1\r\ngame_version=5.2.0\r\ngame_biz=hk4e_cn\r\n",
    )
    .map_err(|error| error.to_string())?;

    let settings = Settings::open(&app_data.settings_path());
    settings.set_default_directory(Some(&fake_game_dir))?;
    settings.update(|saved| {
        saved
            .wishes_last_sync
            .insert(SEED_UID.to_owned(), "2026-11-10 12:05".to_owned());
    })?;

    let db = LocalDb::open(app_data.clone())?;
    db.select_uid("100000002", true)?;
    let profile = db.save_authorization(
        Authorization {
            account_id: "200000001".to_owned(),
            cookie_header: "account_id_v2=seed; ltoken=seed".to_owned(),
            community_cookie: Some("ltoken_v2=seed".to_owned()),
        },
        SEED_UID,
        None,
    )?;
    if let Some(account) = &profile.account {
        let _ = db.save_game_sign_in_record(
            account,
            &GameSignInRecord {
                day: 20_500,
                status: GameSignInStatus::AlreadySigned,
                reward_name: Some("原石".into()),
                reward_count: Some(20),
                month_signed_days: Some(15),
                updated_at: 1_760_000_000,
            },
        );
    }
    db.save_account_profile_cache(&AccountProfileCache {
        uid: SEED_UID.to_owned(),
        nickname: Some("望月旅人".to_owned()),
        region_name: Some("天空岛".to_owned()),
        avatar_url: None,
        adventure_rank: Some(60),
        active_days: Some(986),
        achievement_number: Some(1380),
        avatar_number: Some(70),
        full_fetter_avatar_num: Some(26),
        spiral_abyss: Some("12-3".to_owned()),
        role_combat_round: Some(10),
        updated_at: 1_760_000_000,
    })?;
    db.select_uid(SEED_UID, true)?;
    seed_daily_note_cache(&db)?;
    seed_wishes(&db, &repo_root)?;
    seed_achievements(&db, &repo_root)?;
    roster::save_captured(
        &db,
        SEED_UID,
        &sample_characters(),
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    inventory::save_captured_inventory(
        &db,
        SEED_UID,
        &earlier_sample_inventory(),
        1_759_999_000_000,
    )?;
    inventory::save_captured_inventory(&db, SEED_UID, &sample_inventory(), 1_760_000_000_200)?;
    seed_artifact_plan(&db)?;
    seed_growth_plans(&db)?;
    seed_playtime(&db)?;
    seed_plugins(&db)?;
    seed_daily_note_image_cache(&app_data)?;

    Ok(())
}

fn seed_daily_note_cache(db: &LocalDb) -> Result<(), String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1_760_000_000, |elapsed| elapsed.as_secs());
    db.save_daily_note_cache(&DailyNoteSnapshot {
        uid: SEED_UID.to_owned(),
        current_resin: Some(18),
        max_resin: Some(200),
        resin_recovery_time: Some(87_360),
        finished_task_num: Some(4),
        total_task_num: Some(4),
        is_extra_task_reward_received: Some(true),
        remain_resin_discount_num: Some(3),
        resin_discount_num_limit: Some(3),
        current_expedition_num: Some(5),
        max_expedition_num: Some(5),
        expeditions: vec![
            seeded_expedition(1, "班尼特", 44_280),
            seeded_expedition(2, "菲谢尔", 44_280),
            seeded_expedition(3, "申鹤", 50_700),
            seeded_expedition(4, "夜兰", 50_700),
            seeded_expedition(5, "久岐忍", 60_000),
        ],
        current_home_coin: Some(780),
        max_home_coin: Some(2400),
        home_coin_recovery_time: Some(194_400),
        transformer: Some(DailyNoteTransformer {
            obtained: true,
            reached: false,
            remaining_seconds: 4 * 86_400 + 6 * 3_600,
        }),
        lixing: Some(DailyNoteLixing {
            period: Some(DailyNoteProgress {
                current: 8,
                total: 8,
            }),
            week: Some(DailyNoteProgress {
                current: 5,
                total: 5,
            }),
        }),
        fetched_at: now.saturating_sub(120),
    })
}

fn seeded_expedition(index: usize, name: &str, remained_seconds: u64) -> DailyNoteExpedition {
    DailyNoteExpedition {
        avatar_side_icon: Some(format!(
            "https://act-webstatic.mihoyo.com/hk4e/e20200928calculate/item_avatar_side_icon_u1536f/avatar-{index}.png"
        )),
        name: Some(name.to_owned()),
        finished: false,
        remained_seconds: Some(remained_seconds),
    }
}

fn seed_daily_note_image_cache(app_data: &AppDataDir) -> Result<(), String> {
    const SLOT_ICONS: [(&str, &str); 5] = [
        (
            "https://act-upload.hoyoverse.com/event-ugc-hoyowiki/2026/03/23/326985891/4328202cd795d7c4a7d5cd54e331c43b_8899865024158212772.png",
            "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAYAAADgdz34AAAAW0lEQVR42mPQKl7PQEvMMGrB4LRAKW4C2XjwW/D6+3/aWQAyHIapbgGy4fgsIcsCbIbjsoRkC/AZjs0SkiwgxnB0SwaXD+gSB3RJRXTJB3TJyUOnsBut0ehqAQCE2SU/TndPUgAAAABJRU5ErkJggg==",
        ),
        (
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_ItemIcon_105.png",
            "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAYAAADgdz34AAAAQklEQVR42mNQrShgoCVmGLVgcFoglxRDNh6hFrz782MYWADDNLeAkEUUBRExFlElDmhuAT7xEZxMR8ui0Rpt4CwAABvWZOS6XJjAAAAAAElFTkSuQmCC",
        ),
        (
            "https://upload-static.hoyoverse.com/hoyolab-wiki/2023/04/08/47826599/853777b20dff4c545de10c30b8f4543c_6516157176035038797.png",
            "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAYAAADgdz34AAAAVUlEQVR42mOYlynPQEvMMGrB4LSgKUySbDy4Lfj/4w4cU9UCZIPRMcUW4DIMlzjZFuALMrItQDcAm6vR+SPMAprHAV1SEc3zAV1y8tAr7EZrNLpaAADlm9nk53hKLgAAAABJRU5ErkJggg==",
        ),
        (
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_ItemIcon_102.png",
            "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAYAAADgdz34AAAAZUlEQVR42mOo8pjAQEvMMGrB4LQgxbqMbEyxBf+/P6CdBSDDYZjqFiAbjs8SsizAZjguS0i2AJuB+CwhyQJ8BuGSI9oCYsIbm5rB4wO6xAFdUhFd8gFdcjJdyiKqlaajNRpdLQAAYIJBWdLJIi8AAAAASUVORK5CYII=",
        ),
        (
            "https://act-webstatic.hoyoverse.com/event-static-hoyowiki-admin/2025/06/18/d7c5227477e33128bae30962e89f2716_6574911109510828760.png",
            "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAYAAADgdz34AAAAOElEQVR42mOwyXNioCVmGLVgcFpgGGVGNh6cFrz+9XoYWIALDx0LRiN51IJBbsHQK+xGazS6WgAA1I0crVzDn3sAAAAASUVORK5CYII=",
        ),
    ];
    const AVATARS: [&str; 5] = [
        "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAYAAADgdz34AAAASUlEQVR42mOYZmbGQEvMMGrB4LSgWkeHbDzCLfj/+g4cU90CZMPxWTKCLaB5HIzmg4G1AFsKwhXZJFuAz3BslgwOC0ZrNLpaAAAysHT6NujicAAAAABJRU5ErkJggg==",
        "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAYAAADgdz34AAAASUlEQVR42mMwi5jGQEvMMGrB4LRAx6OabDzCLXj95T8cU90CZMPxWTKCLaB5HIzmg4G1AFsKwhXZJFuAz3BslgwOC0ZrNLpaAABVj7t88rXFrgAAAABJRU5ErkJggg==",
        "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAYAAADgdz34AAAASUlEQVR42mMwa0pgoCVmGLVgcFqgk+1PNh7hFvz/6xWOqW4BsuH4LBnBFtA8DkbzwcBagC0F4Ypski3AZzg2SwaHBaM1Gl0tAACSvKTrCLUvvwAAAABJRU5ErkJggg==",
        "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAYAAADgdz34AAAASUlEQVR42mPoSdFioCVmGLVgcFpQHKRENh7hFvz/+hCOqW4BsuH4LBnBFtA8DkbzwcBagC0F4Ypski3AZzg2SwaHBaM1Gl0tAACBXaaQYKovRAAAAABJRU5ErkJggg==",
        "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAYAAADgdz34AAAASUlEQVR42mOI8eljoCVmGLVgcFrgbVdCNh7hFnz98B+OqW4BsuH4LBnBFtA8DkbzwcBagC0F4Ypski3AZzg2SwaHBaM1Gl0tAAC0g98IY7+8EQAAAABJRU5ErkJggg==",
    ];
    let cache_dir = app_data.image_cache_dir();
    let objects = cache_dir.join("objects");
    fs::create_dir_all(&objects).map_err(|error| error.to_string())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let mut entries = serde_json::Map::new();
    let mut write_entry = |url: &str, encoded: &str| -> Result<(), String> {
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|error| error.to_string())?;
        let digest = Sha256::digest(url.as_bytes());
        let key = sha256_hex(&digest);
        fs::write(objects.join(format!("{key}.png")), &bytes).map_err(|error| error.to_string())?;
        entries.insert(
            url.to_owned(),
            serde_json::json!({
                "key": key,
                "extension": "png",
                "bytes": bytes.len(),
                "lastAccessed": now,
            }),
        );
        Ok(())
    };
    for (url, encoded) in SLOT_ICONS {
        write_entry(url, encoded)?;
    }
    for (index, encoded) in AVATARS.iter().enumerate() {
        write_entry(
            &format!(
                "https://act-webstatic.mihoyo.com/hk4e/e20200928calculate/item_avatar_side_icon_u1536f/avatar-{}.png",
                index + 1
            ),
            encoded,
        )?;
    }
    let index = serde_json::json!({
        "limitBytes": 256_u64 * 1024 * 1024,
        "entries": entries,
    });
    fs::write(
        cache_dir.join("index.json"),
        serde_json::to_vec(&index).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

fn seed_growth_plans(db: &LocalDb) -> Result<(), String> {
    let character_plan = r#"{"current":{"level":80,"phase":5,"talents":[8,8,8]},"target":{"level":90,"phase":6,"talents":[9,9,9]}}"#;
    let weapon_plan = r#"{"current":{"level":80,"phase":5},"target":{"level":90,"phase":6}}"#;
    db.write(|tx| {
        tx.execute(
            "INSERT INTO character_growth_plans (uid, character_key, plan_json) VALUES (?1, ?2, ?3)
             ON CONFLICT(uid, character_key) DO UPDATE SET plan_json = excluded.plan_json",
            rusqlite::params![SEED_UID, "10000032", character_plan],
        )?;
        tx.execute(
            "INSERT INTO weapon_growth_plans (uid, weapon_key, plan_json) VALUES (?1, ?2, ?3)
             ON CONFLICT(uid, weapon_key) DO UPDATE SET plan_json = excluded.plan_json",
            rusqlite::params![SEED_UID, "11509", weapon_plan],
        )?;
        Ok(())
    })
    .map_err(|error| error.clone())
}

#[cfg(target_os = "windows")]
#[expect(
    clippy::too_many_lines,
    reason = "seeded screenshot fixture keeps realistic plugin configs, invalid directories, sources and load log together"
)]
fn seed_plugins(db: &LocalDb) -> Result<(), String> {
    use genshin_go_core::{
        game_proxy::{AGENT_VERSION, BUILTIN_AGENT_DIR, BUILTIN_AGENT_FILE, BUILTIN_AGENT_NAME},
        plugins::{
            load_log::{PluginLoadEntry, PluginLoadLog, SkippedPluginDir, save_log},
            source::{PluginInstallSource, set_plugin_source},
            state::PluginState,
        },
    };

    let root = db.app_data().plugins_root();
    fs::create_dir_all(&root).map_err(|error| error.to_string())?;

    let write_plugin =
        |dir: &str, config: &str, dll: &str, dll_bytes: &[u8]| -> Result<(), String> {
            let base = root.join(dir);
            fs::create_dir_all(&base).map_err(|error| error.to_string())?;
            fs::write(base.join("config.ini"), config).map_err(|error| error.to_string())?;
            fs::write(base.join(dll), dll_bytes).map_err(|error| error.to_string())
        };

    write_plugin(
        "AlphaTool",
        concat!(
            "[General]\r\n",
            "Name=AlphaTool 工具箱\r\n",
            "Version=2.3.0\r\n",
            "Developer=风间千雪\r\n",
            "Description=帧率解锁、画质增强与快捷键整合\r\n",
            "[Enabled]\r\n",
            "Name=启用高速渲染\r\n",
            "Description=关闭垂直同步并启用低延迟渲染\r\n",
            "Type=bool\r\n",
            "Value=1\r\n",
            "[Fps]\r\n",
            "Name=帧率上限\r\n",
            "Description=解锁后的最高帧率\r\n",
            "Type=int\r\n",
            "Value=120\r\n",
            "[Rate]\r\n",
            "Name=渲染倍率\r\n",
            "Description=场景渲染分辨率缩放\r\n",
            "Type=float\r\n",
            "Value=1.5\r\n",
            "[Hotkey]\r\n",
            "Name=快捷按键\r\n",
            "Description=打开设置面板的键盘快捷键\r\n",
            "Type=key\r\n",
            "Value=F8\r\n",
            "[Mode]\r\n",
            "Name=运行模式\r\n",
            "Description=切换性能与画质取向\r\n",
            "Type=enum\r\n",
            "Options=[{\"Value\":\"fast\",\"Label\":\"极速\"},{\"Value\":\"stable\",\"Label\":\"稳定\"},{\"Value\":\"quality\",\"Label\":\"画质\"}]\r\n",
            "Value=fast\r\n",
            "[Pad]\r\n",
            "Name=手柄快捷键\r\n",
            "Description=呼出面板的手柄组合键\r\n",
            "Type=enum\r\n",
            "OptionsSource=gamepad\r\n",
            "Value=X\r\n",
            "[Note]\r\n",
            "Name=自定义标签\r\n",
            "Description=显示在悬浮面板角落的文本\r\n",
            "Type=text\r\n",
            "Value=望月旅人\r\n",
        ),
        "AlphaTool.dll",
        b"alpha-tool-dll",
    )?;
    write_plugin(
        "FufuUnlockerIsland",
        concat!(
            "[General]\r\n",
            "Name=UnlockerIsland\r\n",
            "Version=0.9.0\r\n",
            "Developer=FufuLauncher\r\n",
            "Description=解锁帧率与画质限制\r\n",
            "File=FufuLauncher.UnlockerIsland.dll\r\n",
            "[Unlock]\r\n",
            "Name=解锁帧率\r\n",
            "Description=解除 60 帧限制\r\n",
            "Type=bool\r\n",
            "Value=1\r\n",
            "[Limit]\r\n",
            "Name=帧率上限\r\n",
            "Description=解锁后的目标帧率\r\n",
            "Type=int\r\n",
            "Value=120\r\n",
        ),
        "FufuLauncher.UnlockerIsland.dll",
        b"unlocker-island-dll",
    )?;
    write_plugin(
        "FufuWrappedPlugin",
        concat!(
            "[General]\r\n",
            "Name=WrappedTool\r\n",
            "Version=1.0.0\r\n",
            "Developer=Wrapped\r\n",
            "Description=自动跳过重复对话与过场动画\r\n",
            "[Skip]\r\n",
            "Name=自动跳过剧情\r\n",
            "Description=遇到重复对话时自动跳过\r\n",
            "Type=bool\r\n",
            "Value=1\r\n",
        ),
        "tool.dll",
        b"wrapped-tool-dll",
    )?;
    write_plugin(
        "LegacyTool",
        concat!(
            "[General]\r\n",
            "Name=LegacyTool\r\n",
            "Version=0.8.2\r\n",
            "Developer=Community\r\n",
            "Description=旧版界面简化的轻量工具\r\n",
            "File=legacy.dll\r\n",
        ),
        "legacy.dll",
        b"legacy-tool-dll",
    )?;

    let invalid = |dir: &str, config: Option<&str>, dlls: &[&str]| -> Result<(), String> {
        let base = root.join(dir);
        fs::create_dir_all(&base).map_err(|error| error.to_string())?;
        if let Some(config) = config {
            fs::write(base.join("config.ini"), config).map_err(|error| error.to_string())?;
        }
        for dll in dlls {
            fs::write(base.join(dll), b"stub").map_err(|error| error.to_string())?;
        }
        Ok(())
    };
    invalid("MissingIni", None, &["only.dll"])?;
    invalid(
        "BrokenDll",
        Some("[General]\r\nName=BrokenDll\r\nFile=missing.dll\r\n"),
        &["placeholder.dll"],
    )?;
    invalid(
        "MultiDll",
        Some("[General]\r\nName=MultiDll\r\n"),
        &["a.dll", "b.dll"],
    )?;
    invalid(
        "UnsafeFile",
        Some("[General]\r\nName=UnsafeFile\r\nFile=../evil.dll\r\n"),
        &["ok.dll"],
    )?;

    let mut state = PluginState::default();
    state.injection_enabled = true;
    state.save(db)?;
    for (dir, source) in [
        ("AlphaTool", PluginInstallSource::Catalog),
        ("FufuUnlockerIsland", PluginInstallSource::Url),
        ("FufuWrappedPlugin", PluginInstallSource::Local),
        ("LegacyTool", PluginInstallSource::Local),
    ] {
        set_plugin_source(db, dir, source)?;
    }

    let log = PluginLoadLog {
        recorded_at: "2026-12-27 19:08".into(),
        entries: vec![
            PluginLoadEntry {
                order: 1,
                dir_name: BUILTIN_AGENT_DIR.into(),
                name: BUILTIN_AGENT_NAME.into(),
                version: Some(AGENT_VERSION.into()),
                entry_file: BUILTIN_AGENT_FILE.into(),
                source: "builtin".into(),
                builtin: true,
            },
            PluginLoadEntry {
                order: 2,
                dir_name: "AlphaTool".into(),
                name: "AlphaTool 工具箱".into(),
                version: Some("2.3.0".into()),
                entry_file: "AlphaTool.dll".into(),
                source: "catalog".into(),
                builtin: false,
            },
            PluginLoadEntry {
                order: 3,
                dir_name: "FufuUnlockerIsland".into(),
                name: "UnlockerIsland".into(),
                version: Some("0.9.0".into()),
                entry_file: "FufuLauncher.UnlockerIsland.dll".into(),
                source: "url".into(),
                builtin: false,
            },
            PluginLoadEntry {
                order: 4,
                dir_name: "FufuWrappedPlugin".into(),
                name: "WrappedTool".into(),
                version: Some("1.0.0".into()),
                entry_file: "tool.dll".into(),
                source: "local".into(),
                builtin: false,
            },
            PluginLoadEntry {
                order: 5,
                dir_name: "LegacyTool".into(),
                name: "LegacyTool".into(),
                version: Some("0.8.2".into()),
                entry_file: "legacy.dll".into(),
                source: "local".into(),
                builtin: false,
            },
        ],
        skipped: vec![
            SkippedPluginDir {
                dir_name: "BrokenDll".into(),
                reason: "入口文件不存在".into(),
            },
            SkippedPluginDir {
                dir_name: "MissingIni".into(),
                reason: "缺少 config.ini 或配置无法解析".into(),
            },
            SkippedPluginDir {
                dir_name: "MultiDll".into(),
                reason: "存在多个 .dll 且未声明入口文件".into(),
            },
            SkippedPluginDir {
                dir_name: "UnsafeFile".into(),
                reason: "入口文件路径无效".into(),
            },
        ],
    };
    save_log(db, &log)?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn seed_plugins(_db: &LocalDb) -> Result<(), String> {
    Ok(())
}

fn seed_artifact_plan(db: &LocalDb) -> Result<(), String> {
    let main = |slot: &str, stat: &str, weight: u8| -> Result<MainStatWeight, String> {
        Ok(MainStatWeight {
            slot: artifact_engine::SlotKey::from_key(slot).map_err(|error| error.to_string())?,
            stat: StatKey::from_key(stat).map_err(|error| error.to_string())?,
            weight,
        })
    };
    let substats = |items: &[(&str, u8)]| -> Result<BTreeMap<StatKey, u8>, String> {
        items
            .iter()
            .map(|(stat, weight)| {
                Ok((
                    StatKey::from_key(stat).map_err(|error| error.to_string())?,
                    *weight,
                ))
            })
            .collect()
    };
    let furina = BuildTarget {
        target_id: "furina-main-dps".into(),
        character_key: artifact_engine::CharacterKey::from_key("Furina")
            .map_err(|error| error.to_string())?,
        purpose: "main-dps".into(),
        set_constraint: SetConstraint::FourPiece {
            set_key: ArtifactSetKey::from_key("GoldenTroupe").map_err(|error| error.to_string())?,
        },
        main_stat_weights: vec![
            main("flower", "hp", 100)?,
            main("plume", "atk", 100)?,
            main("sands", "hp_", 100)?,
            main("sands", "enerRech_", 80)?,
            main("goblet", "hydro_dmg_", 100)?,
            main("circlet", "critRate_", 100)?,
            main("circlet", "critDMG_", 100)?,
        ],
        substat_weights: substats(&[
            ("critRate_", 100),
            ("critDMG_", 100),
            ("hp_", 70),
            ("enerRech_", 30),
        ])?,
        crit_rate_cap: Some(100.0),
        energy_recharge_min: None,
        priority: 10,
        enabled: true,
    };
    let ayaka = BuildTarget {
        target_id: "ayaka-main-dps".into(),
        character_key: artifact_engine::CharacterKey::from_key("KamisatoAyaka")
            .map_err(|error| error.to_string())?,
        purpose: "main-dps".into(),
        set_constraint: SetConstraint::FourPiece {
            set_key: ArtifactSetKey::from_key("BlizzardStrayer")
                .map_err(|error| error.to_string())?,
        },
        main_stat_weights: vec![
            main("flower", "hp", 100)?,
            main("plume", "atk", 100)?,
            main("sands", "atk_", 100)?,
            main("goblet", "cryo_dmg_", 100)?,
            main("circlet", "critDMG_", 100)?,
            main("circlet", "critRate_", 100)?,
        ],
        substat_weights: substats(&[
            ("critRate_", 100),
            ("critDMG_", 100),
            ("atk_", 60),
            ("enerRech_", 20),
        ])?,
        crit_rate_cap: Some(100.0),
        energy_recharge_min: None,
        priority: 20,
        enabled: true,
    };
    artifact_store::save_build_target(db, SEED_UID, &furina)?;
    artifact_store::save_build_target(db, SEED_UID, &ayaka)?;
    artifact_store::save_scenario(
        db,
        SEED_UID,
        &ArtifactScenario {
            scenario_id: "scenario-1".into(),
            name: "双队同场".into(),
            policy: ScenarioPolicy {
                equipment: EquipmentPolicy::Borrow,
                allocation: AllocationPolicy::Priority,
            },
        },
    )?;
    Ok(())
}

fn seed_wishes(db: &LocalDb, repo_root: &Path) -> Result<(), String> {
    let uigf_path = repo_root.join("tests/data/uigf-v4.0-initial.json");
    let wish_archive = wishes::archive::Archive::read(&uigf_path)?;
    for group in &wish_archive.groups {
        if group.uid.as_deref() == Some(SEED_UID) {
            let plan = wishes::store::preview(db, SEED_UID, group)?;
            if plan.has_changes() {
                wishes::store::import(db, group, &plan)?;
            }
        }
    }
    // Recent character-banner history gives the seeded overview both up! and
    // 歪 tags, small-pity rate samples and a current 小保底 state.
    let extra = [
        (
            "920000000000000001",
            "2026-11-10 12:00:00",
            "10000136",
            "米提亚",
            "301",
        ),
        (
            "920000000000000002",
            "2026-11-10 12:00:01",
            "10000003",
            "琴",
            "301",
        ),
        (
            "920000000000000003",
            "2026-11-10 12:00:02",
            "10000089",
            "芙宁娜",
            "400",
        ),
        (
            "920000000000000004",
            "2026-11-10 12:00:03",
            "10000003",
            "琴",
            "301",
        ),
        (
            "920000000000000005",
            "2026-11-10 12:00:04",
            "10000136",
            "米提亚",
            "301",
        ),
        (
            "920000000000000006",
            "2026-11-10 12:00:05",
            "10000136",
            "米提亚",
            "301",
        ),
    ]
    .into_iter()
    .map(|(id, time, item_id, name, gacha_type)| {
        let uigf = if gacha_type == "400" {
            "301"
        } else {
            gacha_type
        };
        let mut wish: wishes::archive::Wish = serde_json::from_value(serde_json::json!({
            "id": id,
            "time": time,
            "item_id": item_id,
            "name": name,
            "gacha_type": gacha_type,
            "uigf_gacha_type": uigf,
            "rank_type": "5",
            "item_type": "角色",
            "count": "1"
        }))
        .map_err(|error| format!("祈愿样本无效：{error}"))?;
        wish.normalize(8)?;
        Ok(wish)
    })
    .collect::<Result<Vec<_>, String>>()?;
    wishes::store::insert_synced(db, SEED_UID, &extra)?;
    Ok(())
}

fn seed_achievements(db: &LocalDb, repo_root: &Path) -> Result<(), String> {
    let uiaf_path = repo_root.join("tests/data/uiaf-v1.1.json");
    let achievement_archive = achievements::archive::Archive::read(&uiaf_path)?;
    let achievement_preview = achievements::store::preview(db, SEED_UID, &achievement_archive)?;
    if achievement_preview.has_changes() {
        achievements::store::import(db, &achievement_preview)?;
    }
    Ok(())
}

fn sample_characters() -> Vec<Character> {
    vec![
        Character {
            guid: Some("seed-furina".to_owned()),
            config_id: Some("10000089".to_owned()),
            key: "Furina".to_owned(),
            element: Some("Hydro".to_owned()),
            level: 90,
            ascension: 6,
            constellation: 2,
            talent: Talent {
                auto: 9,
                skill: 10,
                burst: 10,
            },
        },
        Character {
            guid: Some("seed-ayaka".to_owned()),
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
        },
        Character {
            guid: Some("seed-bennett".to_owned()),
            config_id: Some("10000032".to_owned()),
            key: "Bennett".to_owned(),
            element: Some("Pyro".to_owned()),
            level: 90,
            ascension: 6,
            constellation: 2,
            talent: Talent {
                auto: 9,
                skill: 10,
                burst: 10,
            },
        },
    ]
}

#[expect(
    clippy::too_many_lines,
    reason = "seeded screenshot inventory keeps realistic rolls, pending substats and protection examples in one readable fixture"
)]
fn sample_inventory() -> Inventory {
    Inventory {
        weapons: vec![
            Weapon {
                key: "MistsplitterReforged".to_owned(),
                level: 90,
                ascension: 6,
                refinement: 1,
                location: Some("KamisatoAyaka".to_owned()),
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Weapon {
                key: "SplendorOfTranquilWaters".to_owned(),
                level: 90,
                ascension: 6,
                refinement: 1,
                location: Some("Furina".to_owned()),
                lock: Some(true),
                extra: BTreeMap::default(),
            },
        ],
        artifacts: vec![
            Artifact {
                set_key: "BlizzardStrayer".to_owned(),
                slot_key: "flower".to_owned(),
                rarity: 5,
                main_stat_key: "hp".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 21.8,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 10.5,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "atk_".to_owned(),
                        value: 5.8,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: Some("KamisatoAyaka".to_owned()),
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "GoldenTroupe".to_owned(),
                slot_key: "plume".to_owned(),
                rarity: 5,
                main_stat_key: "atk".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 10.5,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 21.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "hp_".to_owned(),
                        value: 5.8,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: Some("Furina".to_owned()),
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "Instructor".to_owned(),
                slot_key: "sands".to_owned(),
                rarity: 4,
                main_stat_key: "eleMas".to_owned(),
                level: 16,
                substats: Vec::new(),
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(false),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "Adventurer".to_owned(),
                slot_key: "goblet".to_owned(),
                rarity: 3,
                main_stat_key: "hp".to_owned(),
                level: 0,
                substats: Vec::new(),
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(false),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "CrimsonWitchOfFlames".to_owned(),
                slot_key: "flower".to_owned(),
                rarity: 5,
                main_stat_key: "hp".to_owned(),
                level: 8,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 11.7,
                        initial_value: Some(3.9),
                        rolls: vec![3.9, 3.9, 3.9],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 7.0,
                        initial_value: Some(7.0),
                        rolls: vec![7.0],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "hp_".to_owned(),
                        value: 4.7,
                        initial_value: Some(4.7),
                        rolls: vec![4.7],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "atk_".to_owned(),
                        value: 5.8,
                        initial_value: Some(5.8),
                        rolls: vec![5.8],
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(false),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "GoldenTroupe".to_owned(),
                slot_key: "flower".to_owned(),
                rarity: 5,
                main_stat_key: "hp".to_owned(),
                level: 0,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 3.1,
                        initial_value: Some(3.1),
                        rolls: vec![3.1],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 6.2,
                        initial_value: Some(6.2),
                        rolls: vec![6.2],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "hp_".to_owned(),
                        value: 4.7,
                        initial_value: Some(4.7),
                        rolls: vec![4.7],
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: vec![Substat {
                    key: "eleMas".to_owned(),
                    value: 16.32,
                    initial_value: None,
                    rolls: Vec::new(),
                    extra: BTreeMap::default(),
                }],
                location: None,
                lock: Some(false),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "EmblemOfSeveredFate".to_owned(),
                slot_key: "sands".to_owned(),
                rarity: 5,
                main_stat_key: "atk_".to_owned(),
                level: 12,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 6.6,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 12.4,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "atk_".to_owned(),
                        value: 4.7,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "Adventurer".to_owned(),
                slot_key: "goblet".to_owned(),
                rarity: 3,
                main_stat_key: "physical_dmg_".to_owned(),
                level: 0,
                substats: Vec::new(),
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "GoldenTroupe".to_owned(),
                slot_key: "flower".to_owned(),
                rarity: 5,
                main_stat_key: "hp".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 10.5,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 21.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "hp_".to_owned(),
                        value: 5.8,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "GoldenTroupe".to_owned(),
                slot_key: "sands".to_owned(),
                rarity: 5,
                main_stat_key: "hp_".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 8.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 21.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "enerRech_".to_owned(),
                        value: 11.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "GoldenTroupe".to_owned(),
                slot_key: "goblet".to_owned(),
                rarity: 5,
                main_stat_key: "hydro_dmg_".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 10.5,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 14.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "GoldenTroupe".to_owned(),
                slot_key: "circlet".to_owned(),
                rarity: 5,
                main_stat_key: "critRate_".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 28.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "hp_".to_owned(),
                        value: 10.5,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "BlizzardStrayer".to_owned(),
                slot_key: "plume".to_owned(),
                rarity: 5,
                main_stat_key: "atk".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 10.5,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 21.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: Some("KamisatoAyaka".to_owned()),
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "BlizzardStrayer".to_owned(),
                slot_key: "sands".to_owned(),
                rarity: 5,
                main_stat_key: "atk_".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 3.1,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 7.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: Some("KamisatoAyaka".to_owned()),
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "BlizzardStrayer".to_owned(),
                slot_key: "goblet".to_owned(),
                rarity: 5,
                main_stat_key: "cryo_dmg_".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 10.5,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 21.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: Some("KamisatoAyaka".to_owned()),
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "BlizzardStrayer".to_owned(),
                slot_key: "circlet".to_owned(),
                rarity: 5,
                main_stat_key: "critDMG_".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 14.0,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "atk_".to_owned(),
                        value: 5.8,
                        initial_value: None,
                        rolls: Vec::new(),
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: Some("KamisatoAyaka".to_owned()),
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "GoldenTroupe".to_owned(),
                slot_key: "sands".to_owned(),
                rarity: 5,
                main_stat_key: "hp_".to_owned(),
                level: 8,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 11.67,
                        initial_value: Some(3.89),
                        rolls: vec![3.89, 3.89, 3.89],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 7.77,
                        initial_value: Some(7.77),
                        rolls: vec![7.77],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "hp_".to_owned(),
                        value: 4.66,
                        initial_value: Some(4.66),
                        rolls: vec![4.66],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "enerRech_".to_owned(),
                        value: 5.83,
                        initial_value: Some(5.83),
                        rolls: vec![5.83],
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(false),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "GoldenTroupe".to_owned(),
                slot_key: "flower".to_owned(),
                rarity: 5,
                main_stat_key: "hp".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 9.3,
                        initial_value: Some(3.1),
                        rolls: vec![3.1, 3.1, 3.1],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 12.4,
                        initial_value: Some(6.2),
                        rolls: vec![6.2, 6.2],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "hp_".to_owned(),
                        value: 9.4,
                        initial_value: Some(4.7),
                        rolls: vec![4.7, 4.7],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "enerRech_".to_owned(),
                        value: 10.4,
                        initial_value: Some(5.2),
                        rolls: vec![5.2, 5.2],
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "BlizzardStrayer".to_owned(),
                slot_key: "plume".to_owned(),
                rarity: 5,
                main_stat_key: "atk".to_owned(),
                level: 20,
                substats: vec![
                    Substat {
                        key: "critRate_".to_owned(),
                        value: 6.2,
                        initial_value: Some(3.1),
                        rolls: vec![3.1, 3.1],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "critDMG_".to_owned(),
                        value: 12.4,
                        initial_value: Some(6.2),
                        rolls: vec![6.2, 6.2],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "atk_".to_owned(),
                        value: 9.4,
                        initial_value: Some(4.7),
                        rolls: vec![4.7, 4.7],
                        extra: BTreeMap::default(),
                    },
                    Substat {
                        key: "eleMas".to_owned(),
                        value: 4.66,
                        initial_value: Some(2.33),
                        rolls: vec![2.33, 2.33],
                        extra: BTreeMap::default(),
                    },
                ],
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(true),
                extra: BTreeMap::default(),
            },
        ],
        materials: BTreeMap::from([
            ("Mora".to_owned(), 7_000_000),
            ("Primogem".to_owned(), 12_800),
            ("HerosWit".to_owned(), 240),
            ("AdventurersExperience".to_owned(), 180),
            ("WanderersAdvice".to_owned(), 120),
            ("SanctifyingElixir".to_owned(), 12),
            ("DustOfEnlightenment".to_owned(), 8),
            ("TeachingsOfResistance".to_owned(), 99),
            ("TeachingsOfFreedom".to_owned(), 99),
            ("WindwheelAster".to_owned(), 60),
            ("EverflameSeed".to_owned(), 20),
            ("AgnidusAgateGemstone".to_owned(), 3),
            ("AgnidusAgateChunk".to_owned(), 9),
            ("AgnidusAgateFragment".to_owned(), 9),
            ("AgnidusAgateSliver".to_owned(), 1),
            ("GoldenRavenInsignia".to_owned(), 24),
            ("SilverRavenInsignia".to_owned(), 30),
            ("TreasureHoarderInsignia".to_owned(), 15),
        ]),
    }
}

fn earlier_sample_inventory() -> Inventory {
    Inventory {
        weapons: vec![Weapon {
            key: "MistsplitterReforged".to_owned(),
            level: 90,
            ascension: 6,
            refinement: 1,
            location: Some("KamisatoAyaka".to_owned()),
            lock: Some(true),
            extra: BTreeMap::default(),
        }],
        artifacts: vec![
            Artifact {
                set_key: "BlizzardStrayer".to_owned(),
                slot_key: "flower".to_owned(),
                rarity: 5,
                main_stat_key: "hp".to_owned(),
                level: 20,
                substats: Vec::new(),
                unactivated_substats: Vec::new(),
                location: Some("KamisatoAyaka".to_owned()),
                lock: Some(true),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "Instructor".to_owned(),
                slot_key: "sands".to_owned(),
                rarity: 4,
                main_stat_key: "eleMas".to_owned(),
                level: 16,
                substats: Vec::new(),
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(false),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "Instructor".to_owned(),
                slot_key: "circlet".to_owned(),
                rarity: 4,
                main_stat_key: "eleMas".to_owned(),
                level: 16,
                substats: Vec::new(),
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(false),
                extra: BTreeMap::default(),
            },
            Artifact {
                set_key: "Adventurer".to_owned(),
                slot_key: "goblet".to_owned(),
                rarity: 3,
                main_stat_key: "hp".to_owned(),
                level: 0,
                substats: Vec::new(),
                unactivated_substats: Vec::new(),
                location: None,
                lock: Some(false),
                extra: BTreeMap::default(),
            },
        ],
        materials: BTreeMap::from([
            ("Mora".to_owned(), 8_690_000),
            ("Primogem".to_owned(), 12_000),
            ("HerosWit".to_owned(), 210),
        ]),
    }
}

fn seed_playtime(db: &LocalDb) -> Result<(), String> {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_secs();
    for offset_days in 0..5_u64 {
        let ended_at = now_secs.saturating_sub(offset_days * 86_400 + 3_600);
        let duration = 1_800 + offset_days * 900;
        let started_at = ended_at.saturating_sub(duration);
        let id = db.playtime_begin(started_at, started_at)?;
        db.playtime_finish(id, ended_at, duration, ended_at)?;
    }
    // One cross-midnight session and one older-than-seven-days session exercise
    // the session filter chips and the lightweight cross-day badge.
    let offset = {
        use chrono::Offset;
        i64::from(chrono::Local::now().offset().fix().local_minus_utc())
    };
    let today = (i64::try_from(now_secs).unwrap_or(i64::MAX) + offset).div_euclid(86_400);
    let local_midnight =
        u64::try_from(today.saturating_mul(86_400).saturating_sub(offset)).unwrap_or(0);
    let midnight_end = if now_secs < local_midnight.saturating_add(3_600) {
        local_midnight.saturating_sub(86_400)
    } else {
        local_midnight
    };
    let cross_start = midnight_end.saturating_sub(1_800);
    let cross_end = midnight_end.saturating_add(1_800);
    let cross_id = db.playtime_begin(cross_start, cross_start)?;
    db.playtime_finish(cross_id, cross_end, 3_600, cross_end)?;
    let old_end = now_secs.saturating_sub(12 * 86_400);
    let old_start = old_end.saturating_sub(2_700);
    let old_id = db.playtime_begin(old_start, old_start)?;
    db.playtime_finish(old_id, old_end, 2_700, old_end)?;
    Ok(())
}
