use super::*;

use crate::encyclopedia::bundled_bytes;
use crate::image_cache::ImageCache;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAC0lEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn data() -> Result<Data, String> {
    Data::parse(&bundled_bytes()?)
}

struct TempDir {
    root: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Result<Self, String> {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("gg-icon-{name}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        Ok(Self { root })
    }

    fn root(&self) -> &Path {
        &self.root
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn png() -> Result<Vec<u8>, String> {
    STANDARD
        .decode(PNG_BASE64)
        .map_err(|error| error.to_string())
}

#[test]
fn parses_legacy_profile_inventory_achievement_encyclopedia_wish_and_note_requests()
-> Result<(), String> {
    for request in [
        json!({ "kind": "character", "key": "Nahida", "configId": "10000073", "rarity": 5 }),
        json!({ "kind": "gacha", "key": "Nahida", "configId": "10000073", "rarity": 5 }),
        json!({ "kind": "weapon", "key": "SplendorOfTranquilWaters", "rarity": 5 }),
        json!({ "kind": "artifact", "setKey": "GoldenTroupe", "slot": "flower", "rarity": 5 }),
        json!({ "kind": "item", "key": "Mora", "rarity": 1 }),
        json!({ "kind": "skill", "key": "Nahida", "slot": "elementalSkill", "element": "Dendro", "configId": "10000073", "rarity": 5 }),
        json!({ "kind": "passive", "key": "Nahida", "element": "Dendro", "configId": "10000073", "index": "0", "rarity": 5 }),
        json!({ "kind": "constellation", "key": "Nahida", "element": "Dendro", "configId": "10000073", "index": "1", "rarity": 5 }),
        json!({ "category": "materials", "key": "Mora", "slot": null }),
        json!({ "kind": "group", "id": 1 }),
        json!({ "kind": "item", "id": 201 }),
        json!({ "category": "characters", "slug": "nahida" }),
        json!({ "category": "artifact-sets", "slug": "goldentroupe", "kind": "slot", "slot": "flower" }),
        json!({ "category": "characters", "slug": "nahida", "kind": "gacha", "configId": "10000073" }),
        json!({ "category": "characters", "slug": "nahida", "kind": "ability", "iconName": "UI_Talent_S_Nahida_01", "element": "Dendro", "configId": "10000073" }),
        json!({ "kind": "slot", "slot": "resin" }),
        json!({ "kind": "expedition_avatar", "url": "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/UI_AvatarIcon_Nahida.png" }),
    ] {
        parse_icon_ref(&request).map_err(|reason| format!("{request}: {reason}"))?;
    }
    assert!(parse_icon_ref(&json!({ "kind": "unknown" })).is_err());
    assert!(parse_icon_ref(&json!({ "category": "unknown", "slug": "x" })).is_err());
    Ok(())
}

#[test]
fn unified_resolution_covers_all_six_pages_with_shared_rules() -> Result<(), String> {
    let data = data()?;
    let cases = [
        (
            json!({ "kind": "character", "key": "Nahida", "configId": "10000073" }),
            "UI_AvatarIcon_Nahida.png",
        ),
        (
            json!({ "kind": "gacha", "key": "Nahida", "configId": "10000073" }),
            "hoyolab-wiki/2022/11/01/47826599/",
        ),
        (
            json!({ "kind": "weapon", "key": "MistsplitterReforged" }),
            "equip/UI_EquipIcon_Sword_Narukami.png",
        ),
        (
            json!({ "kind": "artifact", "setKey": "GoldenTroupe", "slot": "circlet" }),
            ".png",
        ),
        (
            json!({ "kind": "item", "key": "Mora" }),
            "equip/UI_ItemIcon_202.png",
        ),
        (
            json!({ "category": "materials", "key": "Mora", "slot": null }),
            "equip/UI_ItemIcon_202.png",
        ),
        (json!({ "kind": "group", "id": 1 }), ""),
        (
            json!({ "category": "characters", "slug": "nahida" }),
            "UI_AvatarIcon_Nahida.png",
        ),
        (
            json!({ "category": "artifact-sets", "slug": "goldentroupe", "kind": "slot", "slot": "sands" }),
            ".png",
        ),
        (
            json!({ "category": "characters", "slug": "nahida", "kind": "side" }),
            "character_side_icon/UI_AvatarIcon_Side_Nahida.png",
        ),
        (
            json!({ "category": "weapons", "slug": "mistsplitterreforged", "kind": "ascension" }),
            "equip/UI_EquipIcon_Sword_Narukami_Awaken.png",
        ),
        (json!({ "kind": "slot", "slot": "resin" }), ".png"),
        (json!({ "kind": "slot", "slot": "lixing" }), ".png"),
        (
            json!({ "kind": "expedition_avatar", "url": "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/UI_AvatarIcon_Nahida.png" }),
            "UI_AvatarIcon_Nahida.png",
        ),
    ];
    for (request, needle) in cases {
        let url = resolve_icon_request(&data, &request)
            .map_err(|reason| format!("{request}: {reason}"))?;
        assert!(url.starts_with("https://"), "{request} => {url}");
        if !needle.is_empty() {
            assert!(
                url.contains(needle),
                "{request} => {url}, expected {needle}"
            );
        }
    }
    assert_eq!(
        resolve_icon_request(
            &data,
            &json!({ "kind": "character", "key": "NotACharacter" })
        ),
        Err("unresolved")
    );
    assert_eq!(
        resolve_icon_request(
            &data,
            &json!({ "kind": "gacha", "key": "Traveler", "configId": "10000005" })
        ),
        Err("splash_unavailable")
    );
    Ok(())
}

#[test]
fn ability_icon_resolution_uses_identity_override_and_avatar_fallback() -> Result<(), String> {
    let data = data()?;
    let skill = resolve_icon_request(
        &data,
        &json!({ "kind": "skill", "key": "Nahida", "slot": "elementalSkill", "element": "Dendro", "configId": "10000073" }),
    )
    .map_err(str::to_owned)?;
    let entry = data.by_good_key("Nahida").ok_or("missing Nahida entry")?;
    let character = data.character(entry).ok_or("missing Nahida character")?;
    let depot = character
        .skill_depots()
        .into_iter()
        .next()
        .ok_or("missing Nahida depot")?;
    let encyclopedia_skill = resolve_icon_request(
        &data,
        &json!({
            "category": "characters",
            "slug": "nahida",
            "kind": "ability",
            "iconName": depot.elemental_skill.icon_name,
            "element": "Dendro",
            "configId": "10000073"
        }),
    )
    .map_err(str::to_owned)?;
    let avatar = resolve_icon_request(
        &data,
        &json!({ "kind": "character", "key": "Nahida", "configId": "10000073" }),
    )
    .map_err(str::to_owned)?;
    assert_eq!(skill, encyclopedia_skill);
    assert_ne!(skill, avatar);
    Ok(())
}

#[tokio::test]
async fn six_page_requests_hit_one_offline_cached_instance() -> Result<(), String> {
    let data = data()?;
    let temp = TempDir::new("offline-six")?;
    let cache = ImageCache::open_disabled_for_test(temp.root());
    let png = png()?;

    let achievement_group = data
        .entries(Category::AchievementGroups)
        .first()
        .copied()
        .ok_or("missing achievement group")?;
    let group_id = data
        .internal_id(achievement_group)
        .ok_or("missing group id")?;
    let requests = [
        json!({ "kind": "character", "key": "Nahida", "configId": "10000073", "rarity": 5 }),
        json!({ "category": "materials", "key": "Mora", "slot": null }),
        json!({ "kind": "item", "id": 201 }),
        json!({ "category": "characters", "slug": "nahida" }),
        json!({ "category": "weapons", "slug": "mistsplitterreforged" }),
        json!({ "kind": "slot", "slot": "resin" }),
        json!({ "kind": "slot", "slot": "home_coin" }),
        json!({ "kind": "expedition_avatar", "url": "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/UI_AvatarIcon_Nahida.png" }),
        json!({ "kind": "group", "id": group_id }),
    ];

    let mut expected = Vec::new();
    for request in &requests {
        let url = resolve_icon_request(&data, request)
            .map_err(|reason| format!("{request}: {reason}"))?;
        let path = cache
            .preload_for_test(&url, &png)
            .ok_or_else(|| format!("seed {url} failed"))?;
        expected.push((request.clone(), path));
    }
    for (request, path) in &expected {
        let result = icon_json(&data, &cache, request).await;
        assert_eq!(result.status, "ready", "{request}");
        assert_eq!(
            result.path.as_deref().map(PathBuf::from),
            Some(path.clone()),
            "{request}"
        );
        assert!(result.reason.is_none(), "{request}");
    }

    // Missing/unresolved requests remain structured and never fetch offline.
    let missing = icon_json(&data, &cache, &json!({ "kind": "unknown" })).await;
    assert_eq!(missing.status, "missing");
    assert_eq!(missing.reason.as_deref(), Some("unresolved"));
    Ok(())
}

#[test]
fn icon_pipeline_guard_forbids_page_caches_and_duplicate_bridge_endpoints() -> Result<(), String> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let bridge_files = [
        "crates/workbench/src/profile_bridge.rs",
        "crates/workbench/src/inventory/bridge.rs",
        "crates/workbench/src/achievements/bridge.rs",
        "crates/workbench/src/encyclopedia/bridge.rs",
        "crates/workbench/src/wishes/bridge.rs",
        "crates/workbench/src/launcher/home_game_bridge.rs",
    ];
    for relative in bridge_files {
        let source = fs::read_to_string(repo.join(relative)).map_err(|error| error.to_string())?;
        for forbidden in [
            "ImageCache::open",
            "Placeholder::new",
            "ImageCategory",
            "ImageOutcome::Placeholder",
            "async fn icon(",
            "daily_note_icon",
        ] {
            assert!(
                !source.contains(forbidden),
                "{relative} must not contain `{forbidden}`; use NativeIcons/icon_bridge"
            );
        }
    }
    assert!(
        !repo.join("ui/profile/icon_cache.ts").exists(),
        "ui/profile/icon_cache.ts must stay deleted; use ui/iconLoader.ts"
    );
    let ui_files = [
        "ui/profile/parts.tsx",
        "ui/inventory/parts.tsx",
        "ui/home/daily-note.tsx",
        "ui/achievements/parts.tsx",
        "ui/encyclopedia/parts.tsx",
        "ui/wishes/WishesPage.tsx",
    ];
    for relative in ui_files {
        let source = fs::read_to_string(repo.join(relative)).map_err(|error| error.to_string())?;
        for forbidden in [
            "iconPathCache",
            "Map<string, string | null>",
            "new Map<string, string>",
            "NativeProfile.icon",
            "InventoryBridge.icon",
            "AchievementsBridge.icon",
            "EncyclopediaBridge.icon",
            "NativeWishes.icon",
            "NativeHomeGame.dailyNoteIcon",
            "loadProfileIcon",
            "loadInventoryIcon",
            "loadAchievementIcon",
            "loadEncyclopediaIcon",
            "loadWishIcon",
        ] {
            assert!(
                !source.contains(forbidden),
                "{relative} must not contain `{forbidden}`; use ui/iconLoader.ts"
            );
        }
    }
    Ok(())
}
