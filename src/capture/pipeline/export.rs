//! GOOD v3 conversion for the captured inventory and roster aggregates.
//!
//! Only the four built-in-capture categories are exported. Material counts are
//! aggregated from the captured item list and translated through the
//! encyclopedia's GOOD-key index, so the inventory and growth pages never need
//! an external material source.

use std::collections::{BTreeMap, BTreeSet};

use auto_artifactarium::r#gen::protos::{AvatarInfo, Item};
use serde::Serialize;

use super::AchievementCapture;
use crate::capture::game_data::{GameData, Resolver, SkillType};

const FORMAT: &str = "GOOD";
const VERSION: u8 = 3;
const SOURCE: &str = "Genshin-Go";

/// `AvatarInfo.prop_map` key for the character level.
const PROP_LEVEL: u32 = 4001;
/// `AvatarInfo.prop_map` key for the character ascension phase.
const PROP_ASCENSION: u32 = 1002;
/// `AvatarInfo.avatar_type` value for a playable character.
const AVATAR_TYPE_FORMAL: u32 = 1;
/// GOOD artifact levels stop at +20.
const MAX_ARTIFACT_LEVEL: u8 = 20;

/// One GOOD v3 export document.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Export {
    pub(crate) format: &'static str,
    pub(crate) version: u8,
    pub(crate) source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) metadata: Option<Metadata>,
    pub(crate) characters: Vec<Character>,
    pub(crate) weapons: Vec<Weapon>,
    pub(crate) artifacts: Vec<Artifact>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) materials: BTreeMap<String, u32>,
    pub(crate) achievements: Vec<u32>,
    #[serde(skip)]
    pub(crate) achievement_capture: AchievementCapture,
    #[serde(skip)]
    pub(crate) warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Metadata {
    pub(crate) uid: String,
}

/// One owned playable character.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Character {
    pub(crate) key: String,
    pub(crate) level: u8,
    pub(crate) ascension: u8,
    pub(crate) constellation: u8,
    pub(crate) talent: Talent,
}

/// Talent levels in GOOD order.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct Talent {
    pub(crate) auto: u8,
    pub(crate) skill: u8,
    pub(crate) burst: u8,
}

/// One owned weapon.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Weapon {
    pub(crate) key: String,
    pub(crate) level: u8,
    pub(crate) ascension: u8,
    pub(crate) refinement: u8,
    pub(crate) location: String,
    pub(crate) lock: bool,
}

/// One owned artifact.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Artifact {
    pub(crate) set_key: String,
    pub(crate) slot_key: String,
    pub(crate) rarity: u8,
    pub(crate) main_stat_key: String,
    pub(crate) level: u8,
    pub(crate) substats: Vec<Substat>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) unactivated_substats: Vec<Substat>,
    pub(crate) location: String,
    pub(crate) lock: bool,
}

/// One aggregated artifact substat.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Substat {
    pub(crate) key: String,
    pub(crate) value: f64,
    pub(crate) initial_value: f64,
    pub(crate) rolls: Vec<f64>,
}

impl Export {
    pub(super) fn build(
        uid: Option<u32>,
        items: &BTreeMap<u64, Item>,
        characters: &BTreeMap<u64, AvatarInfo>,
        achievements: &BTreeSet<u32>,
        achievement_capture: &AchievementCapture,
        data: &GameData,
        material_keys: &BTreeMap<u32, String>,
    ) -> Self {
        let mut resolver = data.resolver();
        let locations = equipment_locations(characters, &mut resolver);
        let characters = export_characters(characters, &mut resolver);
        let (weapons, artifacts, materials, missing_main_stats) =
            export_items(items, &locations, &mut resolver, material_keys);
        let mut warnings = resolver.warnings();
        if let Some(warning) = missing_main_stat_warning(&missing_main_stats) {
            warnings.push(warning);
        }
        Self {
            format: FORMAT,
            version: VERSION,
            source: SOURCE,
            metadata: uid.map(|uid| Metadata {
                uid: uid.to_string(),
            }),
            characters,
            weapons,
            artifacts,
            materials,
            achievements: achievements.iter().copied().collect(),
            achievement_capture: *achievement_capture,
            warnings,
        }
    }

    /// Returns readable notices for entries skipped because a mapping is missing.
    #[must_use]
    pub(crate) fn warnings(&self) -> &[String] {
        &self.warnings
    }
}

fn equipment_locations(
    characters: &BTreeMap<u64, AvatarInfo>,
    resolver: &mut Resolver<'_>,
) -> BTreeMap<u64, String> {
    let mut locations = BTreeMap::new();
    for character in characters
        .values()
        .filter(|character| character.avatar_type == AVATAR_TYPE_FORMAL)
    {
        let Some(mapped) = resolver.character(character.avatar_id) else {
            continue;
        };
        for guid in &character.equip_guid_list {
            locations.insert(*guid, mapped.key.clone());
        }
    }
    locations
}

fn export_characters(
    characters: &BTreeMap<u64, AvatarInfo>,
    resolver: &mut Resolver<'_>,
) -> Vec<Character> {
    characters
        .values()
        .filter(|character| character.avatar_type == AVATAR_TYPE_FORMAL)
        .filter_map(|character| export_character(character, resolver))
        .collect()
}

fn export_character(character: &AvatarInfo, resolver: &mut Resolver<'_>) -> Option<Character> {
    let key = resolver.character(character.avatar_id)?.key.clone();
    let level = bounded_u8(property(character, PROP_LEVEL)?, 1, 100)?;
    let ascension = bounded_u8(property(character, PROP_ASCENSION)?, 0, 6)?;
    let constellation = bounded_u8(u64::try_from(character.talent_id_list.len()).ok()?, 0, 6)?;
    let mut talent = Talent {
        auto: 1,
        skill: 1,
        burst: 1,
    };
    for (&id, &level) in &character.skill_level_map {
        let Some(kind) = resolver.skill(id) else {
            continue;
        };
        let level = bounded_u8(u64::from(level), 1, 15).unwrap_or(1);
        match kind {
            SkillType::Auto => talent.auto = level,
            SkillType::Skill => talent.skill = level,
            SkillType::Burst => talent.burst = level,
        }
    }
    Some(Character {
        key,
        level,
        ascension,
        constellation,
        talent,
    })
}

fn property(character: &AvatarInfo, id: u32) -> Option<u64> {
    let value = character.prop_map.get(&id)?;
    u64::try_from(value.val).ok()
}

fn bounded_u8(value: u64, minimum: u8, maximum: u8) -> Option<u8> {
    u8::try_from(value)
        .ok()
        .filter(|value| (minimum..=maximum).contains(value))
}

pub(super) fn export_items(
    items: &BTreeMap<u64, Item>,
    locations: &BTreeMap<u64, String>,
    resolver: &mut Resolver<'_>,
    material_keys: &BTreeMap<u32, String>,
) -> (
    Vec<Weapon>,
    Vec<Artifact>,
    BTreeMap<String, u32>,
    BTreeSet<u32>,
) {
    let mut weapons = Vec::new();
    let mut artifacts = Vec::new();
    let mut materials = BTreeMap::<String, u32>::new();
    let mut missing_main_stats = BTreeSet::new();
    for item in items.values() {
        if item.has_equip() {
            let equip = item.equip();
            let location = locations.get(&item.guid).cloned().unwrap_or_default();
            if equip.has_weapon() {
                if let Some(weapon) = export_weapon(
                    item.item_id,
                    equip.weapon(),
                    location,
                    equip.is_locked,
                    resolver,
                ) {
                    weapons.push(weapon);
                }
            } else if equip.has_reliquary()
                && let Some(artifact) = export_artifact(
                    item.item_id,
                    equip.reliquary(),
                    location,
                    equip.is_locked,
                    resolver,
                    &mut missing_main_stats,
                )
            {
                artifacts.push(artifact);
            }
        } else if item.has_material() {
            // Unmapped new-version materials keep their game item ID so the
            // inventory can show the original key with a safe fallback hint.
            let key = material_keys
                .get(&item.item_id)
                .cloned()
                .unwrap_or_else(|| item.item_id.to_string());
            let count = item.material().count;
            materials
                .entry(key)
                .and_modify(|total| *total = total.saturating_add(count))
                .or_insert(count);
        }
    }
    (weapons, artifacts, materials, missing_main_stats)
}

fn export_weapon(
    item_id: u32,
    weapon: &auto_artifactarium::r#gen::protos::Weapon,
    location: String,
    lock: bool,
    resolver: &mut Resolver<'_>,
) -> Option<Weapon> {
    let mapped = resolver.weapon(item_id)?;
    let level = bounded_u8(u64::from(weapon.level), 1, 100)?;
    let ascension = bounded_u8(u64::from(weapon.promote_level), 0, 6)?;
    let refinement = weapon.affix_map.values().copied().max().unwrap_or(0);
    let refinement = u8::try_from(refinement).ok()?.checked_add(1)?.min(5);
    Some(Weapon {
        key: mapped.key.clone(),
        level,
        ascension,
        refinement,
        location,
        lock,
    })
}

fn export_artifact(
    item_id: u32,
    artifact: &auto_artifactarium::r#gen::protos::Reliquary,
    location: String,
    lock: bool,
    resolver: &mut Resolver<'_>,
    missing_main_stats: &mut BTreeSet<u32>,
) -> Option<Artifact> {
    let mapped = resolver.artifact(item_id)?;
    let level = bounded_u8(
        u64::from(artifact.level.checked_sub(1)?),
        0,
        MAX_ARTIFACT_LEVEL,
    )?;
    let Some(main_stat_key) = main_stat_key(artifact.main_prop_id) else {
        missing_main_stats.insert(artifact.main_prop_id);
        return None;
    };
    Some(Artifact {
        set_key: mapped.set.clone(),
        slot_key: mapped.slot.good_name().to_owned(),
        rarity: mapped.rarity,
        main_stat_key: main_stat_key.to_owned(),
        level,
        substats: aggregate_substats(&artifact.append_prop_id_list, resolver),
        unactivated_substats: aggregate_substats(&artifact.unactivated_prop_id_list, resolver),
        location,
        lock,
    })
}

#[derive(Default)]
struct StatGroup {
    total: f64,
    initial: f64,
    rolls: Vec<f64>,
}

/// Groups affix rolls by property. `rolls` keeps every roll including the
/// initial one; `total` is their sum and `initial` is the first roll.
fn aggregate_substats(ids: &[u32], resolver: &mut Resolver<'_>) -> Vec<Substat> {
    let mut grouped: BTreeMap<String, StatGroup> = BTreeMap::new();
    for id in ids {
        let Some(affix) = resolver.affix(*id) else {
            continue;
        };
        let value = affix.value;
        let group = grouped.entry(affix.property.clone()).or_default();
        if group.rolls.is_empty() {
            group.initial = value;
        }
        group.total += value;
        group.rolls.push(value);
    }
    grouped
        .into_iter()
        .map(|(property, group)| {
            let percentage = property.ends_with('_');
            Substat {
                key: property,
                value: round_stat(percentage, group.total),
                initial_value: round_stat(percentage, group.initial),
                rolls: group.rolls,
            }
        })
        .collect()
}

/// Rounds a stat the way the game displays it: half-up, one decimal place for
/// percentages and whole numbers for flat values.
pub(super) fn round_stat(percentage: bool, value: f64) -> f64 {
    if percentage {
        ((value * 10.0) + 0.5 + 1e-9).floor() / 10.0
    } else {
        (value + 0.5 + 1e-9).floor()
    }
}

fn missing_main_stat_warning(ids: &BTreeSet<u32>) -> Option<String> {
    if ids.is_empty() {
        return None;
    }
    let shown = ids
        .iter()
        .take(10)
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join("、");
    let total = if ids.len() > 10 {
        format!("（共 {} 项）", ids.len())
    } else {
        String::new()
    };
    Some(format!(
        "游戏数据表缺少圣遗物主词条映射：{shown}{total}。本次同步已跳过这些条目，请更新游戏数据表。"
    ))
}

/// Maps the game's artifact main-property IDs to GOOD keys.
///
/// These are `ReliquaryMainPropExcelConfigData` content IDs rather than protocol
/// field numbers, so they do not rotate with the packet layout. The same
/// property appears under several rarity-specific IDs. Elemental resistance
/// main properties (`10009`-`10015`) are not artifact main stats and stay
/// unmapped.
pub(super) fn main_stat_key(id: u32) -> Option<&'static str> {
    Some(match id {
        10_001 | 13_001 | 14_001 | 15_001 => "hp",
        10_002 | 13_002 | 15_002 | 10_980 | 30_980 | 50_980 => "hp_",
        10_003 | 12_001 | 13_003 | 15_003 => "atk",
        10_004 | 13_004 | 15_004 | 10_990 | 30_990 | 50_990 => "atk_",
        10_005 | 13_005 | 15_005 => "def",
        10_006 | 13_006 | 15_006 | 10_970 | 30_970 | 50_970 => "def_",
        10_007 | 10_960 => "enerRech_",
        10_008 | 13_010 | 15_007 | 10_950 | 30_930 | 50_880 => "eleMas",
        13_007 | 30_960 => "critRate_",
        13_008 | 30_950 => "critDMG_",
        13_009 | 30_940 => "heal_",
        15_008 | 50_960 => "pyro_dmg_",
        15_009 | 50_950 => "electro_dmg_",
        15_010 | 50_940 => "cryo_dmg_",
        15_011 | 50_930 => "hydro_dmg_",
        15_012 | 50_920 => "anemo_dmg_",
        15_013 | 50_910 => "geo_dmg_",
        15_014 | 50_900 => "dendro_dmg_",
        15_015 | 50_890 => "physical_dmg_",
        _ => return None,
    })
}
