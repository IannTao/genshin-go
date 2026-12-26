//! GOOD v3 conversion for the captured inventory and roster aggregates.
//!
//! Only the four built-in-capture categories are exported. Material counts are
//! aggregated from the captured item list and translated through the
//! encyclopedia's GOOD-key index, so the inventory and growth pages never need
//! an external material source.

use std::collections::{BTreeMap, BTreeSet};

use auto_artifactarium::r#gen::protos::{
    AvatarInfo, Item, equip::Detail as EquipDetail, item::Detail as ItemDetail,
};
use serde::Serialize;

use super::AchievementCapture;
use crate::capture::game_data::{GameData, Resolver};
use genshin_data::container::SkillKind;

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
pub struct Export {
    pub format: &'static str,
    pub version: u8,
    pub source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    pub characters: Vec<Character>,
    pub weapons: Vec<Weapon>,
    pub artifacts: Vec<Artifact>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub materials: BTreeMap<String, u32>,
    pub achievements: Vec<u32>,
    #[serde(skip)]
    pub achievement_capture: AchievementCapture,
    #[serde(skip)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Metadata {
    pub uid: String,
}

/// One owned playable character.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Character {
    pub key: String,
    pub level: u8,
    pub ascension: u8,
    pub constellation: u8,
    pub talent: Talent,
}

/// Talent levels in GOOD order.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Talent {
    pub auto: u8,
    pub skill: u8,
    pub burst: u8,
}

/// One owned weapon.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Weapon {
    pub key: String,
    pub level: u8,
    pub ascension: u8,
    pub refinement: u8,
    pub location: String,
    pub lock: bool,
}

/// One owned artifact.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub set_key: String,
    pub slot_key: String,
    pub rarity: u8,
    pub main_stat_key: String,
    pub level: u8,
    pub substats: Vec<Substat>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unactivated_substats: Vec<Substat>,
    pub location: String,
    pub lock: bool,
}

/// One aggregated artifact substat.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Substat {
    pub key: String,
    pub value: f64,
    pub initial_value: f64,
    pub rolls: Vec<f64>,
}

impl Export {
    pub fn build(
        uid: Option<u32>,
        items: &BTreeMap<u64, Item>,
        characters: &BTreeMap<u64, AvatarInfo>,
        achievements: &BTreeSet<u32>,
        achievement_capture: &AchievementCapture,
        primogem: Option<i64>,
        data: &GameData,
    ) -> Self {
        let mut resolver = data.resolver();
        let locations = equipment_locations(characters, &mut resolver);
        let characters = export_characters(characters, &mut resolver);
        let (weapons, artifacts, mut materials) = export_items(items, &locations, &mut resolver);
        if let Some(primogem) = primogem
            .and_then(|value| u64::try_from(value).ok())
            .and_then(|value| u32::try_from(value).ok())
        {
            materials.insert("Primogem".to_owned(), primogem);
        }
        let warnings = resolver.warnings();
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
    pub fn warnings(&self) -> &[String] {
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
            SkillKind::Auto => talent.auto = level,
            SkillKind::Skill => talent.skill = level,
            SkillKind::Burst => talent.burst = level,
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

pub fn export_items(
    items: &BTreeMap<u64, Item>,
    locations: &BTreeMap<u64, String>,
    resolver: &mut Resolver<'_>,
) -> (Vec<Weapon>, Vec<Artifact>, BTreeMap<String, u32>) {
    let mut weapons = Vec::new();
    let mut artifacts = Vec::new();
    let mut materials = BTreeMap::<String, u32>::new();
    for item in items.values() {
        match item.detail.as_ref() {
            Some(ItemDetail::Equip(equip)) => {
                let location = locations.get(&item.guid).cloned().unwrap_or_default();
                match equip.detail.as_ref() {
                    Some(EquipDetail::Weapon(weapon)) => {
                        if let Some(weapon) =
                            export_weapon(item.item_id, weapon, location, equip.is_locked, resolver)
                        {
                            weapons.push(weapon);
                        }
                    }
                    Some(EquipDetail::Reliquary(reliquary)) => {
                        if let Some(artifact) = export_artifact(
                            item.item_id,
                            reliquary,
                            location,
                            equip.is_locked,
                            resolver,
                        ) {
                            artifacts.push(artifact);
                        }
                    }
                    _ => {}
                }
            }
            Some(ItemDetail::Material(material)) => {
                // Unmapped new-version materials keep their game item ID so the
                // inventory can show the original key with a safe fallback hint.
                let key = resolver
                    .material(item.item_id)
                    .map_or_else(|| item.item_id.to_string(), str::to_owned);
                let count = material.count;
                materials
                    .entry(key)
                    .and_modify(|total| *total = total.saturating_add(count))
                    .or_insert(count);
            }
            _ => {}
        }
    }
    (weapons, artifacts, materials)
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
) -> Option<Artifact> {
    let mapped = resolver.artifact(item_id)?;
    let level = bounded_u8(
        u64::from(artifact.level.checked_sub(1)?),
        0,
        MAX_ARTIFACT_LEVEL,
    )?;
    let main_stat_key = resolver.main_prop(artifact.main_prop_id)?.to_owned();
    Some(Artifact {
        set_key: mapped.set.clone(),
        slot_key: mapped.slot.clone(),
        rarity: mapped.rarity,
        main_stat_key,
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
///
/// `game-data-v2` keeps the game's raw sub-stat values, where percentage stats
/// are fractional shares of the stat (for example `0.0117`). GOOD uses display
/// percentage points (`1.17`), so percentage rows are scaled before rounding.
fn aggregate_substats(ids: &[u32], resolver: &mut Resolver<'_>) -> Vec<Substat> {
    let mut grouped: BTreeMap<String, StatGroup> = BTreeMap::new();
    for id in ids {
        let Some(affix) = resolver.sub_affix(*id) else {
            continue;
        };
        let percentage = affix.property.ends_with('_');
        let value = if percentage {
            affix.value * 100.0
        } else {
            affix.value
        };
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
pub fn round_stat(percentage: bool, value: f64) -> f64 {
    if percentage {
        ((value * 10.0) + 0.5 + 1e-9).floor() / 10.0
    } else {
        (value + 0.5 + 1e-9).floor()
    }
}
