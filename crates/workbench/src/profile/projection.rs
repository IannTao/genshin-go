//! Pure profile projection helpers (roster, detail, presets, editor and wear JSON).
//! Domain and revision ownership: `docs/architecture/profile-domain.md`.

use crate::encyclopedia::{Category as EncyclopediaCategory, Data};
use crate::error_text::{Notice, danger, local_db, tone_key};
use crate::inventory::{ArtifactSnapshotEntry, EquipmentProjection, stat_label};
use crate::presets::{self, Automation, Preset, PresetSlotBinding, Slot, WearOutcome, auto_wear};
use crate::profile::view::{
    Description, DetailView, EditorState, PickerState, PresetCtx, RefreshedEquipment, WearState,
};
use genshin_go_core::game_proxy::{
    GameProxyAccess, GameProxyStatus,
    protocol::{Artifact as AgentArtifact, ArtifactSlot},
};
use genshin_go_core::roster::Character;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn identity(character: &Character) -> String {
    character
        .guid
        .as_deref()
        .map(str::trim)
        .filter(|guid| !guid.is_empty())
        .map_or_else(
            || {
                format!(
                    "{}:{}",
                    character.key,
                    character.element.as_deref().unwrap_or_default()
                )
            },
            str::to_owned,
        )
}

pub(crate) fn element_label(value: &str) -> &str {
    match value {
        "Anemo" => "风",
        "Geo" => "岩",
        "Electro" => "雷",
        "Dendro" => "草",
        "Hydro" => "水",
        "Pyro" => "火",
        "Cryo" => "冰",
        other => other,
    }
}

pub(crate) const fn encyclopedia_element_label(
    element: crate::encyclopedia::entities::Element,
) -> &'static str {
    use crate::encyclopedia::entities::Element;
    match element {
        Element::Pyro => "火",
        Element::Hydro => "水",
        Element::Anemo => "风",
        Element::Electro => "雷",
        Element::Dendro => "草",
        Element::Cryo => "冰",
        Element::Geo => "岩",
    }
}

pub(crate) fn traveler_name(config_id: Option<&str>) -> &'static str {
    match config_id {
        Some("10000005") => "空",
        Some("10000007") => "荧",
        _ => "旅行者",
    }
}

pub(crate) fn describe(character: &Character, data: Option<&Data>) -> Description {
    let entry = data
        .and_then(|data| data.by_good_key(&character.key))
        .filter(|entry| entry.category() == EncyclopediaCategory::Characters);
    let name = entry.zip(data).map_or_else(
        || "未识别的角色".to_owned(),
        |(entry, data)| {
            if data
                .character(entry)
                .is_some_and(genshin_go_core::encyclopedia::entities::Character::is_traveler)
            {
                traveler_name(character.config_id.as_deref()).to_owned()
            } else {
                data.name(entry).to_owned()
            }
        },
    );
    let element = character
        .element
        .as_deref()
        .map(element_label)
        .map(str::to_owned)
        .or_else(|| {
            entry
                .zip(data)
                .and_then(|(entry, data)| data.character(entry))
                .and_then(|character| character.element)
                .map(encyclopedia_element_label)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "未知".into());
    let rarity = entry
        .zip(data)
        .and_then(|(entry, data)| data.rarity(entry))
        .map_or_else(|| "未知".into(), |rarity| format!("{} 星", rarity.value()));
    Description {
        name,
        element,
        rarity,
        entry,
    }
}

pub(crate) fn display_name(character: &Character, data: Option<&Data>) -> String {
    data.and_then(|data| data.by_good_key(&character.key))
        .filter(|entry| entry.category() == EncyclopediaCategory::Characters)
        .zip(data)
        .map_or_else(
            || "未识别的角色".to_owned(),
            |(entry, data)| data.name(entry).to_owned(),
        )
}

pub(crate) fn artifact_name(data: Option<&Data>, set_key: &str) -> String {
    data.and_then(|data| {
        crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::ArtifactSets, set_key)
    })
    .zip(data)
    .map_or_else(
        || "未识别的圣遗物".to_owned(),
        |(entry, data)| data.name(entry).to_owned(),
    )
}

pub(crate) fn status_json(source_ms: i64) -> Value {
    let time = crate::profile::snapshot_time(source_ms);
    match time {
        Some(time) => json!({
            "known": true,
            "source": "内置抓包",
            "display": time.display,
            "relative": time.relative,
            "stale": time.stale,
            "staleLabel": if time.stale { Some("数据已过期") } else { None },
        }),
        None => json!({
            "known": false,
            "source": "内置抓包",
            "display": null,
            "relative": null,
            "stale": false,
            "staleLabel": null,
        }),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one roster card projection keeps avatar, weapon, artifact and talent summaries together"
)]
pub(crate) fn roster_card_json(
    character: &Character,
    data: Option<&Data>,
    equipment: &EquipmentProjection,
) -> Value {
    let element = character
        .element
        .as_deref()
        .map_or_else(String::new, |value| element_label(value).to_owned());
    let element_key = character.element.as_deref().unwrap_or("none");
    let target = data.and_then(|data| {
        crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Characters, &character.key)
    });
    let name = target.zip(data).map_or_else(
        || character.key.clone(),
        |(entry, data)| {
            if data
                .character(entry)
                .is_some_and(genshin_go_core::encyclopedia::entities::Character::is_traveler)
            {
                traveler_name(character.config_id.as_deref()).to_owned()
            } else {
                data.name(entry).to_owned()
            }
        },
    );
    let rarity = character_rarity(data, &character.key);
    let weapon_type_key = target
        .zip(data)
        .and_then(|(entry, data)| data.character(entry))
        .map(|row| row.weapon_type.as_key());
    let weapon_type_label_value =
        weapon_type_key.map_or_else(|| "未知".to_owned(), weapon_type_label);
    let equipped_weapon = equipment.first_weapon(&character.key);
    let weapon = equipped_weapon.map_or(Value::Null, |weapon| {
        let entry = data.and_then(|data| {
            crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Weapons, &weapon.key)
        });
        let weapon_name = entry.zip(data).map_or_else(
            || weapon.key.clone(),
            |(entry, data)| data.name(entry).to_owned(),
        );
        let rarity = entry
            .zip(data)
            .and_then(|(entry, data)| data.rarity(entry))
            .map_or(4, crate::encyclopedia::entities::Rarity::value);
        json!({
            "key": weapon.key,
            "name": weapon_name,
            "level": weapon.level,
            "refinement": weapon.refinement,
            "ascension": weapon.ascension,
            "rarity": rarity,
            "icon": {
                "kind": "weapon",
                "key": weapon.key,
                "rarity": rarity,
            },
        })
    });
    let artifact_set = equipment
        .artifacts
        .as_ref()
        .ok()
        .and_then(Option::as_ref)
        .and_then(|projection| {
            let artifacts = projection.for_character(&character.key);
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for artifact in artifacts {
                *counts.entry(artifact.set_key.as_str()).or_default() += 1;
            }
            let best_key = counts
                .into_iter()
                .max_by_key(|(set_key, count)| (*count, *set_key))
                .map(|(set_key, _)| set_key)?;
            artifacts
                .iter()
                .find(|artifact| artifact.set_key == best_key)
                .map(|artifact| {
                    let set_name = artifact_name(data, &artifact.set_key);
                    let rarity = artifact.rarity;
                    let set_key = artifact.set_key.clone();
                    let slot = artifact.slot_key.clone();
                    json!({
                        "setKey": set_key,
                        "name": set_name,
                        "slot": slot,
                        "rarity": rarity,
                        "icon": {
                            "kind": "artifact",
                            "setKey": set_key,
                            "slot": slot,
                            "rarity": rarity,
                        },
                    })
                })
        })
        .unwrap_or(Value::Null);
    json!({
        "identity": identity(character),
        "key": character.key,
        "elementKey": element_key,
        "elementLabel": element,
        "elementBadge": if element.is_empty() { None } else { Some(format!("{element}元素")) },
        "testIdOpen": format!("roster-character-open-{}-{element_key}", character.key),
        "testIdIcon": format!("roster-character-icon-{}-{element_key}", character.key),
        "name": name,
        "level": character.level,
        "ascension": character.ascension,
        "constellation": character.constellation,
        "constellationLabel": format!("{}命", character.constellation),
        "rarity": rarity,
        "weaponTypeKey": weapon_type_key,
        "weaponTypeLabel": weapon_type_label_value,
        "levelLine": format!(
            "等级 {} · 突破 {} · 命座 {}",
            character.level, character.ascension, character.constellation
        ),
        "talentLine": format!(
            "天赋：{}、{}、{}",
            character.talent.auto, character.talent.skill, character.talent.burst
        ),
        "talents": [character.talent.auto, character.talent.skill, character.talent.burst],
        "growthKey": growth_item_key(character, data),
        "weapon": weapon,
        "artifactSet": artifact_set,
        "icon": {
            "kind": "character",
            "key": character.key,
            "configId": character.config_id,
            "rarity": rarity,
        },
        "gachaIcon": {
            "kind": "gacha",
            "key": character.key,
            "configId": character.config_id,
            "rarity": rarity,
        },
    })
}

pub(crate) fn weapon_type_label(value: &str) -> String {
    match value {
        "Sword" => "单手剑",
        "Claymore" => "双手剑",
        "Polearm" => "长柄武器",
        "Bow" => "弓",
        "Catalyst" => "法器",
        other => other,
    }
    .to_owned()
}

pub(crate) fn character_rarity(data: Option<&Data>, key: &str) -> Option<u8> {
    let data = data?;
    let entry = crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Characters, key)?;
    data.rarity(entry)
        .map(crate::encyclopedia::entities::Rarity::value)
}

pub(crate) fn data_skill_depot<'a>(
    character: &'a crate::encyclopedia::entities::Character,
    element: Option<&str>,
) -> Option<&'a crate::encyclopedia::entities::SkillDepot> {
    use crate::encyclopedia::entities::{CharacterDepots, Element};
    match &character.skill_depots {
        CharacterDepots::Single(depot) => Some(depot.as_ref()),
        CharacterDepots::Traveler(traveler) => {
            let wanted = element
                .and_then(|value| {
                    Element::ALL
                        .iter()
                        .copied()
                        .find(|item| item.as_key() == value)
                })
                .unwrap_or(Element::Anemo);
            traveler
                .skill_depots
                .iter()
                .find(|depot| depot.element == wanted)
                .map(|depot| &depot.skills)
        }
    }
}

pub(crate) fn ability_icon_ref(
    kind: &str,
    character: &Character,
    slot: &str,
    index: Option<usize>,
    rarity: u8,
) -> Value {
    json!({
        "kind": kind,
        "key": character.key,
        "configId": character.config_id,
        "element": character.element,
        "slot": slot,
        "index": index.map(|value| value.to_string()),
        "rarity": rarity,
    })
}

pub(crate) fn growth_item_key(character: &Character, data: Option<&Data>) -> String {
    use crate::encyclopedia::entities::{Element, TravelerGrowthKey};
    let Some(data) = data else {
        return character.key.clone();
    };
    let Some(entry) = crate::item_icon::resolve_item_entry(
        data,
        EncyclopediaCategory::Characters,
        &character.key,
    ) else {
        return character.key.clone();
    };
    let Some(row) = data.character(entry) else {
        return character.key.clone();
    };
    if row.is_traveler() {
        let element = character
            .element
            .as_deref()
            .and_then(|value| {
                Element::ALL
                    .iter()
                    .copied()
                    .find(|item| item.as_key() == value)
            })
            .unwrap_or(Element::Anemo);
        return TravelerGrowthKey::for_element(element).as_key().to_owned();
    }
    data.internal_id(entry)
        .map_or_else(|| character.key.clone(), |id| id.to_string())
}

#[expect(
    clippy::too_many_lines,
    reason = "one weapon projection keeps equipped stats, icon and fallback state together"
)]
pub(crate) fn weapon_json(view: &DetailView<'_>) -> Value {
    let weapon_type = view
        .data
        .and_then(|data| {
            crate::item_icon::resolve_item_entry(
                data,
                EncyclopediaCategory::Characters,
                &view.character.key,
            )
        })
        .zip(view.data)
        .and_then(|(entry, data)| data.character(entry))
        .map_or("Sword", |row| row.weapon_type.as_key());
    let equipped = view.equipment.first_weapon(&view.character.key);
    let Some(weapon) = equipped else {
        return json!({
            "equipped": false,
            "key": Value::Null,
            "name": format!("未装备{}", weapon_type_label(weapon_type)),
            "weaponTypeKey": weapon_type,
            "weaponTypeLabel": weapon_type_label(weapon_type),
            "level": 0,
            "refinement": 0,
            "ascension": 0,
            "baseAttack": Value::Null,
            "secondaryLabel": Value::Null,
            "secondaryValue": Value::Null,
            "rarity": Value::Null,
            "icon": Value::Null,
            "testId": "profile-character-detail-weapon",
            "iconTestId": "profile-character-detail-weapon-icon",
        });
    };
    let entry = view.data.and_then(|data| {
        crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Weapons, &weapon.key)
    });
    let (name, rarity, base_attack, secondary_label, secondary_value) =
        entry.zip(view.data).map_or_else(
            || {
                (
                    weapon.key.clone(),
                    4_u8,
                    Value::Null,
                    Value::Null,
                    Value::Null,
                )
            },
            |(entry, data)| {
                let row = data.weapon(entry);
                let rarity = row.map_or(4, |row| row.rarity.value());
                let base_attack = row
                    .and_then(|row| {
                        data.growth().and_then(|growth| {
                            crate::encyclopedia::calc::weapon_stats(
                                row,
                                growth,
                                crate::encyclopedia::calc::WeaponTrial::new(
                                    weapon.level,
                                    weapon.ascension,
                                    weapon.refinement,
                                ),
                            )
                            .ok()
                        })
                    })
                    .map(|stats| format!("{:.0}", stats.attack))
                    .or_else(|| row.map(|row| format!("{:.0}", row.base_attack)))
                    .map_or(Value::Null, Value::String);
                let secondary = row
                    .and_then(|row| {
                        let stat = row.secondary_stat?;
                        let label = stat_label(stat.as_key()).to_owned();
                        let value = row.secondary_stat_text.clone().unwrap_or_else(|| {
                            format!("{:.1}%", row.base_secondary_stat.unwrap_or(0.0) * 100.0)
                        });
                        Some((label, value))
                    })
                    .map_or((Value::Null, Value::Null), |(label, value)| {
                        (Value::String(label), Value::String(value))
                    });
                (
                    data.name(entry).to_owned(),
                    rarity,
                    base_attack,
                    secondary.0,
                    secondary.1,
                )
            },
        );
    json!({
        "equipped": true,
        "key": weapon.key,
        "name": name,
        "weaponTypeKey": weapon_type,
        "weaponTypeLabel": weapon_type_label(weapon_type),
        "level": weapon.level,
        "refinement": weapon.refinement,
        "ascension": weapon.ascension,
        "baseAttack": base_attack,
        "secondaryLabel": secondary_label,
        "secondaryValue": secondary_value,
        "rarity": rarity,
        "icon": {
            "kind": "weapon",
            "key": weapon.key,
            "rarity": rarity,
        },
        "testId": "profile-character-detail-weapon",
        "iconTestId": "profile-character-detail-weapon-icon",
    })
}

pub(crate) fn is_percent_stat(key: &str) -> bool {
    key.ends_with('_')
}

pub(crate) fn format_good_stat(key: &str, value: f64) -> String {
    if is_percent_stat(key) {
        format!("{value:.1}%")
    } else {
        format!("{value:.0}")
    }
}

pub(crate) fn format_fraction_stat(key: &str, value: f64) -> String {
    if is_percent_stat(key) {
        format!("{:.1}%", value * 100.0)
    } else {
        format!("{value:.0}")
    }
}

pub(crate) fn equipped_snapshot<'a>(
    view: &'a DetailView<'_>,
) -> (
    Option<&'a str>,
    &'a [ArtifactSnapshotEntry],
    Option<&'a str>,
) {
    match &view.equipment.artifacts {
        Ok(Some(projection)) => (
            Some(projection.captured_at.as_str()),
            projection.for_character(&view.character.key),
            None,
        ),
        Ok(None) => (None, &[], None),
        Err(error) => (None, &[], Some(error.as_str())),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one artifact projection keeps the snapshot status, five slot rows, set effects and refreshed equipment together"
)]
pub(crate) fn artifacts_json(
    view: &DetailView<'_>,
    refreshed: Option<&RefreshedEquipment>,
    captured_at: Option<&str>,
    artifacts: &[ArtifactSnapshotEntry],
    artifact_error: Option<&str>,
) -> Value {
    let by_slot: BTreeMap<&str, &ArtifactSnapshotEntry> = artifacts
        .iter()
        .map(|artifact| (artifact.slot_key.as_str(), artifact))
        .collect();
    let snapshot_available = captured_at.is_some();
    let mut slots = Vec::new();
    if snapshot_available && artifact_error.is_none() {
        for slot in Slot::ALL {
            let test_id = format!("profile-character-detail-artifact-{}", slot.key());
            if let Some(artifact) = by_slot.get(slot.key()) {
                let content = format!(
                    "{} · {} · +{} · {}",
                    slot.label(),
                    artifact_name(view.data, &artifact.set_key),
                    artifact.level,
                    stat_label(&artifact.main_stat_key)
                );
                let main_value = view.data.and_then(|data| data.growth()).and_then(|growth| {
                    let rarity =
                        crate::encyclopedia::entities::Rarity::from_value(artifact.rarity).ok()?;
                    let stat =
                        crate::encyclopedia::keys::StatKey::from_key(&artifact.main_stat_key)
                            .ok()?;
                    growth
                        .artifact_main_stats
                        .value(rarity, artifact.level, stat)
                        .ok()
                });
                let main_stat_value = main_value.map_or_else(String::new, |value| {
                    format_fraction_stat(&artifact.main_stat_key, value)
                });
                let substats: Vec<Value> = artifact
                    .substats
                    .iter()
                    .map(|stat| {
                        json!({
                            "key": stat.key,
                            "label": stat_label(&stat.key),
                            "value": format_good_stat(&stat.key, stat.value),
                            "raw": stat.value,
                            "rolls": stat.rolls.len(),
                        })
                    })
                    .collect();
                let substats_text = artifact
                    .substats
                    .iter()
                    .map(|stat| {
                        format!(
                            "{} +{}",
                            stat_label(&stat.key),
                            format_good_stat(&stat.key, stat.value)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                slots.push(json!({
                    "slotKey": slot.key(),
                    "slotLabel": slot.label(),
                    "testId": test_id,
                    "content": content,
                    "hasArtifact": true,
                    "setKey": artifact.set_key,
                    "setName": artifact_name(view.data, &artifact.set_key),
                    "rarity": artifact.rarity,
                    "level": artifact.level,
                    "mainStatKey": artifact.main_stat_key,
                    "mainStatLabel": stat_label(&artifact.main_stat_key),
                    "mainStatValue": main_stat_value,
                    "substats": substats,
                    "substatsText": substats_text,
                    "icon": {
                        "kind": "artifact",
                        "setKey": artifact.set_key,
                        "slot": slot.key(),
                        "rarity": artifact.rarity,
                    },
                    "iconTestId": format!(
                        "profile-character-detail-artifact-icon-{}",
                        slot.key()
                    ),
                }));
            } else {
                slots.push(json!({
                    "slotKey": slot.key(),
                    "slotLabel": slot.label(),
                    "testId": test_id,
                    "content": format!("{} · 空位", slot.label()),
                    "hasArtifact": false,
                    "setKey": Value::Null,
                    "setName": Value::Null,
                    "rarity": Value::Null,
                    "level": Value::Null,
                    "mainStatKey": Value::Null,
                    "mainStatLabel": Value::Null,
                    "mainStatValue": Value::Null,
                    "substats": [],
                    "substatsText": "",
                    "icon": null,
                    "iconTestId": null,
                }));
            }
        }
    }
    let mut set_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut set_first: BTreeMap<&str, &ArtifactSnapshotEntry> = BTreeMap::new();
    for artifact in artifacts {
        *set_counts.entry(artifact.set_key.as_str()).or_default() += 1;
        set_first
            .entry(artifact.set_key.as_str())
            .or_insert(artifact);
    }
    let set_effects: Vec<Value> = set_counts
        .iter()
        .filter(|(_, count)| **count >= 2)
        .map(|(set_key, count)| {
            let entry = view.data.and_then(|data| {
                crate::item_icon::resolve_item_entry(
                    data,
                    EncyclopediaCategory::ArtifactSets,
                    set_key,
                )
            });
            let (set_name, two_piece, four_piece, rarity) = entry
                .zip(view.data)
                .and_then(|(entry, data)| {
                    let set = data.artifact_set(entry)?;
                    Some((
                        set.name.clone(),
                        set.two_piece_effect.clone().unwrap_or_default(),
                        set.four_piece_effect.clone().unwrap_or_default(),
                        set.rarities
                            .iter()
                            .map(|row| row.value())
                            .max()
                            .unwrap_or(5),
                    ))
                })
                .unwrap_or_else(|| {
                    (
                        artifact_name(view.data, set_key),
                        String::new(),
                        String::new(),
                        5,
                    )
                });
            let slot = set_first
                .get(set_key)
                .map_or("flower", |artifact| artifact.slot_key.as_str());
            let mut effects = Vec::new();
            if !two_piece.is_empty() {
                effects.push(json!({"pieces": 2, "text": two_piece}));
            }
            if !four_piece.is_empty() && *count >= 4 {
                effects.push(json!({"pieces": 4, "text": four_piece}));
            }
            json!({
                "setKey": set_key,
                "setName": set_name,
                "count": count,
                "rarity": rarity,
                "icon": {
                    "kind": "artifact",
                    "setKey": set_key,
                    "slot": slot,
                    "rarity": rarity,
                },
                "effects": effects,
                "twoPiece": two_piece,
                "fourPiece": four_piece,
            })
        })
        .collect();
    let refreshed_json = refreshed
        .filter(|refreshed| refreshed.character_guid == identity(view.character))
        .map(|refreshed| {
            let rows = ArtifactSlot::ALL
                .into_iter()
                .map(|slot| {
                    let content = if refreshed.slots.iter().any(|equipped| equipped.slot == slot) {
                        format!("{} · 已装备", slot.label())
                    } else {
                        format!("{} · 空位", slot.label())
                    };
                    json!({
                        "slotKey": slot.key(),
                        "testId": format!("profile-character-detail-refreshed-{}", slot.key()),
                        "content": content,
                    })
                })
                .collect::<Vec<_>>();
            json!({
                "title": "装备实时刷新",
                "slots": rows,
            })
        });
    let (captured_text, stale) = match captured_at {
        Some(raw) => {
            let time = crate::profile::snapshot_time_from_raw(raw);
            let text = time.as_ref().map_or_else(
                || {
                    format!(
                        "采集时间：{}",
                        crate::inventory::archive::CaptureTime::format_display(raw)
                    )
                },
                |time| format!("采集时间：{} · {}", time.display, time.relative),
            );
            (Some(text), time.as_ref().is_some_and(|time| time.stale))
        }
        None => (None, false),
    };
    json!({
        "error": artifact_error.as_ref().map(|error| {
            danger(format!(
                "无法读取圣遗物快照：{}",
                local_db(error)
            ))
            .message()
            .to_owned()
        }),
        "hasSnapshot": snapshot_available,
        "capturedText": captured_text,
        "stale": stale,
        "staleLabel": if stale { Some("数据已过期") } else { None },
        "emptyText": "暂无穿戴圣遗物快照",
        "count": artifacts.len(),
        "slots": slots,
        "setEffects": set_effects,
        "refreshed": refreshed_json,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one static panel projection keeps base, weapon and artifact stat aggregation together"
)]
#[expect(
    clippy::collapsible_if,
    reason = "one static panel projection keeps base, weapon and artifact stat aggregation together"
)]
pub(crate) fn static_stats_json(
    view: &DetailView<'_>,
    artifacts: &[ArtifactSnapshotEntry],
) -> Value {
    use crate::encyclopedia::calc;
    let character_entry = view.data.and_then(|data| {
        crate::item_icon::resolve_item_entry(
            data,
            EncyclopediaCategory::Characters,
            &view.character.key,
        )
    });
    let data_character = character_entry
        .zip(view.data)
        .and_then(|(entry, data)| data.character(entry));
    let mut hp = data_character
        .and_then(|row| row.base_stats.map(|stats| stats.hp))
        .unwrap_or(0.0);
    let mut attack = data_character
        .and_then(|row| row.base_stats.map(|stats| stats.attack))
        .unwrap_or(0.0);
    let mut defense = data_character
        .and_then(|row| row.base_stats.map(|stats| stats.defense))
        .unwrap_or(0.0);
    let mut crit_rate = data_character
        .and_then(|row| row.base_stats.map(|stats| stats.crit_rate))
        .unwrap_or(0.05);
    let mut crit_damage = data_character
        .and_then(|row| row.base_stats.map(|stats| stats.crit_damage))
        .unwrap_or(0.5);
    let mut hp_pct = 0.0;
    let mut attack_pct = 0.0;
    let mut defense_pct = 0.0;
    let mut elemental_mastery = 0.0;
    let mut energy_recharge = 0.0;
    if let (Some(character), Some(growth)) =
        (data_character, view.data.and_then(|data| data.growth()))
    {
        if let Ok(stats) = calc::character_stats(
            character,
            growth,
            calc::CharacterTrial::new(
                view.character.level.clamp(1, 100),
                view.character.ascension.min(6),
            )
            .with_constellation(view.character.constellation.min(6)),
        ) {
            hp = stats.hp;
            attack = stats.attack;
            defense = stats.defense;
            crit_rate = stats.crit_rate;
            crit_damage = stats.crit_damage;
            if let Some(specialized) = stats.specialized {
                apply_stat_fraction(
                    specialized.stat.as_key(),
                    specialized.value,
                    &mut hp,
                    &mut attack,
                    &mut defense,
                    &mut hp_pct,
                    &mut attack_pct,
                    &mut defense_pct,
                    &mut crit_rate,
                    &mut crit_damage,
                    &mut elemental_mastery,
                    &mut energy_recharge,
                );
            }
            if let Some(data) = view.data
                && let Some(weapon_entry) = weapon_entry_for(view, data)
                && let Some(weapon) = data.weapon(weapon_entry)
                && let Ok(stats) = calc::weapon_stats(
                    weapon,
                    growth,
                    calc::WeaponTrial::new(
                        view.character.level.min(90),
                        view.character.ascension.min(6),
                        1,
                    ),
                )
            {
                attack += stats.attack;
                if let Some(secondary) = stats.secondary {
                    apply_stat_fraction(
                        secondary.stat.as_key(),
                        secondary.value,
                        &mut hp,
                        &mut attack,
                        &mut defense,
                        &mut hp_pct,
                        &mut attack_pct,
                        &mut defense_pct,
                        &mut crit_rate,
                        &mut crit_damage,
                        &mut elemental_mastery,
                        &mut energy_recharge,
                    );
                }
            }
        }
    }
    let growth = view.data.and_then(|data| data.growth());
    for artifact in artifacts {
        let key = artifact.main_stat_key.as_str();
        if let (Some(growth), Ok(stat), Ok(rarity)) = (
            growth,
            crate::encyclopedia::keys::StatKey::from_key(key),
            crate::encyclopedia::entities::Rarity::from_value(artifact.rarity),
        ) && let Ok(value) = growth
            .artifact_main_stats
            .value(rarity, artifact.level, stat)
        {
            apply_stat_fraction(
                key,
                value,
                &mut hp,
                &mut attack,
                &mut defense,
                &mut hp_pct,
                &mut attack_pct,
                &mut defense_pct,
                &mut crit_rate,
                &mut crit_damage,
                &mut elemental_mastery,
                &mut energy_recharge,
            );
        }
        for substat in &artifact.substats {
            let key = substat.key.as_str();
            let raw = substat.value;
            let value = if is_percent_stat(key) {
                raw / 100.0
            } else {
                raw
            };
            apply_stat_fraction(
                key,
                value,
                &mut hp,
                &mut attack,
                &mut defense,
                &mut hp_pct,
                &mut attack_pct,
                &mut defense_pct,
                &mut crit_rate,
                &mut crit_damage,
                &mut elemental_mastery,
                &mut energy_recharge,
            );
        }
    }
    let final_hp = hp * (1.0 + hp_pct);
    let final_attack = attack * (1.0 + attack_pct);
    let final_defense = defense * (1.0 + defense_pct);
    json!({
        "summary": "基础 + 武器 + 圣遗物词条汇总",
        "rows": [
            {"label": "生命值上限", "value": format!("{final_hp:.0}"), "testId": "profile-character-detail-stat-hp"},
            {"label": "攻击力", "value": format!("{final_attack:.0}"), "testId": "profile-character-detail-stat-attack"},
            {"label": "防御力", "value": format!("{final_defense:.0}"), "testId": "profile-character-detail-stat-defense"},
            {"label": "元素精通", "value": format!("{elemental_mastery:.0}"), "testId": "profile-character-detail-stat-elemental-mastery"},
            {"label": "暴击率 / 暴击伤害", "value": format!("{:.1}% / {:.1}%", crit_rate * 100.0, crit_damage * 100.0), "testId": "profile-character-detail-stat-crit-pair"},
            {"label": "元素充能效率", "value": format!("{:.1}%", (1.0 + energy_recharge) * 100.0), "testId": "profile-character-detail-stat-energy-recharge"},
        ],
    })
}

pub(crate) fn weapon_entry_for(
    view: &DetailView<'_>,
    data: &Data,
) -> Option<crate::encyclopedia::EntryRef> {
    let equipped = view.equipment.first_weapon(&view.character.key)?;
    crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Weapons, &equipped.key)
}

#[expect(
    clippy::too_many_arguments,
    reason = "one flat accumulator keeps every static panel stat updated from the same entry point"
)]
pub(crate) fn apply_stat_fraction(
    key: &str,
    value: f64,
    hp: &mut f64,
    attack: &mut f64,
    defense: &mut f64,
    hp_pct: &mut f64,
    attack_pct: &mut f64,
    defense_pct: &mut f64,
    crit_rate: &mut f64,
    crit_damage: &mut f64,
    elemental_mastery: &mut f64,
    energy_recharge: &mut f64,
) {
    match key {
        "hp" => *hp += value,
        "hp_" => *hp_pct += value,
        "atk" => *attack += value,
        "atk_" => *attack_pct += value,
        "def" => *defense += value,
        "def_" => *defense_pct += value,
        "eleMas" => *elemental_mastery += value,
        "enerRech_" => *energy_recharge += value,
        "critRate_" => *crit_rate += value,
        "critDMG_" => *crit_damage += value,
        _ => {}
    }
}

pub(crate) fn notice_json(notice: &Notice) -> Value {
    json!({
        "tone": tone_key(notice.tone()),
        "message": notice.message(),
    })
}

pub(crate) fn wear_guid(character: &Character) -> Option<u64> {
    character
        .guid
        .as_deref()
        .map(str::trim)
        .filter(|guid| !guid.is_empty())
        .and_then(|guid| guid.parse().ok())
}

pub(crate) fn wear_gate(
    status: &GameProxyStatus,
    proxy: &GameProxyAccess,
    uid: &str,
) -> (bool, String) {
    if !status.writable() {
        return (
            false,
            status
                .read_only_hint()
                .unwrap_or("游戏内代理不可用，已禁用穿戴。")
                .to_owned(),
        );
    }
    match proxy.active_uid() {
        None => (false, "代理未上报已验证的实际登录 UID，已禁用穿戴。".into()),
        Some(active) if active != uid => (
            false,
            format!("实际登录 UID {active} 与当前浏览 UID {uid} 不一致，已禁用穿戴。"),
        ),
        Some(_) => (true, String::new()),
    }
}

pub(crate) fn binding_text(
    data: Option<&Data>,
    binding: &PresetSlotBinding,
    warehouse: &[ArtifactSnapshotEntry],
) -> String {
    let mut text = format!(
        "{} +{} {}",
        artifact_name(data, &binding.set_key),
        binding.level,
        stat_label(&binding.main_stat_key)
    );
    if is_missing(binding, warehouse) {
        text.push_str("（缺失）");
    }
    text
}

pub(crate) fn is_missing(binding: &PresetSlotBinding, warehouse: &[ArtifactSnapshotEntry]) -> bool {
    !warehouse.is_empty()
        && !warehouse
            .iter()
            .any(|artifact| artifact.instance_guid == binding.instance_guid)
}

pub(crate) fn slot_summary(
    preset: &Preset,
    data: Option<&Data>,
    warehouse: &[ArtifactSnapshotEntry],
) -> String {
    Slot::ALL
        .into_iter()
        .map(|slot| match preset.slot(slot) {
            Some(binding) => format!(
                "{}：{}",
                slot.label(),
                binding_text(data, binding, warehouse)
            ),
            None => format!("{}：空位", slot.label()),
        })
        .collect::<Vec<_>>()
        .join(" ｜ ")
}

pub(crate) fn automation_status_text(
    enabled: bool,
    writable: bool,
    global_auto_enabled: bool,
) -> &'static str {
    match (enabled, writable, global_auto_enabled) {
        (true, true, true) => "自动穿戴：已开启",
        (true, true, false) => "自动穿戴：已开启（等待全局自动穿戴开启）",
        (true, false, _) => "自动穿戴：已开启（代理离线）",
        (false, true, _) => "自动穿戴：未开启",
        (false, false, _) => "自动穿戴：未开启（代理离线）",
    }
}

pub(crate) fn scene_summary(automation: &Automation) -> String {
    if automation.scene_ids.is_empty() {
        "场景条件：不限制".into()
    } else {
        format!("场景条件：{}", automation.scene_ids.join("、"))
    }
}

pub(crate) fn team_summary(
    preset: &Preset,
    owner_name: &str,
    roster: &[Character],
    data: Option<&Data>,
) -> String {
    let teammates: Vec<String> = preset
        .automation
        .team_members
        .iter()
        .map(|member| member.trim())
        .filter(|member| !member.is_empty() && *member != preset.character_guid.trim())
        .map(|guid| {
            roster
                .iter()
                .find(|member| identity(member) == guid)
                .map_or_else(
                    || "未识别的角色".to_owned(),
                    |member| display_name(member, data),
                )
        })
        .collect();
    if teammates.is_empty() {
        "队伍条件：不限制".into()
    } else {
        format!("队伍条件：{} + {}", owner_name, teammates.join("、"))
    }
}

pub(crate) fn team_names(
    preset: &Preset,
    roster: &[Character],
    data: Option<&Data>,
) -> Vec<String> {
    preset
        .automation
        .team_members
        .iter()
        .map(|member| member.trim())
        .filter(|member| !member.is_empty() && *member != preset.character_guid.trim())
        .map(|guid| {
            roster
                .iter()
                .find(|member| identity(member) == guid)
                .map_or_else(
                    || "未识别的角色".to_owned(),
                    |member| display_name(member, data),
                )
        })
        .collect()
}

pub(crate) fn automation_conditions_summary(
    preset: &Preset,
    owner_name: &str,
    roster: &[Character],
    data: Option<&Data>,
) -> String {
    let scenes = if preset.automation.scene_ids.is_empty() {
        "不限".to_owned()
    } else {
        preset.automation.scene_ids.join("、")
    };
    let teammates = team_names(preset, roster, data);
    let team = if teammates.is_empty() {
        "不限".to_owned()
    } else {
        format!("{owner_name} + {}", teammates.join("、"))
    };
    format!("场景：{scenes} · 队伍：{team}")
}

pub(crate) fn preset_owner<'a>(roster: &'a [Character], preset: &Preset) -> Option<&'a Character> {
    roster
        .iter()
        .find(|character| identity(character) == preset.character_guid)
}

pub(crate) fn owner_name_for(view: &DetailView<'_>, preset: &Preset) -> String {
    preset_owner(view.roster, preset).map_or_else(
        || preset.character_name.clone(),
        |character| display_name(character, view.data),
    )
}

pub(crate) fn owner_from_guid(roster: &[Character], data: Option<&Data>, guid: u64) -> String {
    roster
        .iter()
        .find(|character| wear_guid(character) == Some(guid))
        .map_or_else(
            || "其他角色".to_owned(),
            |character| display_name(character, data),
        )
}

pub(crate) fn owner_from_location(
    roster: &[Character],
    data: Option<&Data>,
    location: &str,
) -> String {
    roster
        .iter()
        .find(|character| character.key == location)
        .map_or_else(
            || location.to_owned(),
            |character| display_name(character, data),
        )
}

pub(crate) fn character_icon_json(data: Option<&Data>, character: &Character) -> Value {
    json!({
        "kind": "character",
        "key": character.key,
        "configId": character.config_id,
        "rarity": character_rarity(data, &character.key),
    })
}

pub(crate) fn preset_set_summary(preset: &Preset, data: Option<&Data>) -> String {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for binding in &preset.slots {
        if let Some(entry) = counts
            .iter_mut()
            .find(|(set_key, _)| set_key == &binding.set_key)
        {
            entry.1 += 1;
        } else {
            counts.push((binding.set_key.clone(), 1));
        }
    }
    if counts.is_empty() {
        return "未绑定圣遗物".to_owned();
    }
    counts.sort_by(|first, second| second.1.cmp(&first.1).then_with(|| first.0.cmp(&second.0)));
    counts
        .into_iter()
        .map(|(set_key, count)| {
            let name = artifact_name(data, &set_key);
            if count >= 2 {
                format!("{name} {count} 件")
            } else {
                name
            }
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

pub(crate) fn slot_status_meta(status_key: &str) -> (&'static str, &'static str) {
    match status_key {
        "ready" => ("就绪", "positive"),
        "borrow" => ("从其他角色转移", "info"),
        "empty" => ("空位保留", "neutral"),
        "mismatch" => ("指纹不符", "warning"),
        "missing" => ("实例缺失", "danger"),
        _ => ("待核验", "pending"),
    }
}

pub(crate) struct SlotValidation {
    owner: String,
    status_key: &'static str,
    status_label: String,
    status_tone: &'static str,
}

#[expect(
    clippy::too_many_lines,
    reason = "one slot validator keeps agent and local warehouse status, owner and tone rules together"
)]
pub(crate) fn validate_slot(
    preset: &Preset,
    binding: &PresetSlotBinding,
    ctx: &PresetCtx<'_>,
) -> SlotValidation {
    if let Some(artifacts) = ctx.agent_artifacts {
        let Ok(guid) = binding.instance_guid.trim().parse::<u64>() else {
            return SlotValidation {
                owner: "缺失".to_owned(),
                status_key: "missing",
                status_label: slot_status_meta("missing").0.to_owned(),
                status_tone: slot_status_meta("missing").1,
            };
        };
        let Some(artifact) = artifacts.iter().find(|artifact| artifact.guid == guid) else {
            return SlotValidation {
                owner: "缺失".to_owned(),
                status_key: "missing",
                status_label: slot_status_meta("missing").0.to_owned(),
                status_tone: slot_status_meta("missing").1,
            };
        };
        let owner = artifact
            .equipped_by
            .map(|owner_guid| owner_from_guid(ctx.view.roster, ctx.view.data, owner_guid));
        if artifact.fingerprint != binding.expected_fingerprint() {
            return SlotValidation {
                owner: owner.unwrap_or_else(|| "未装备".to_owned()),
                status_key: "mismatch",
                status_label: slot_status_meta("mismatch").0.to_owned(),
                status_tone: slot_status_meta("mismatch").1,
            };
        }
        if let Some(owner_guid) = artifact.equipped_by {
            let owned_by_target = preset_owner(ctx.view.roster, preset)
                .and_then(wear_guid)
                .is_some_and(|target| target == owner_guid);
            let owner_name = owner_from_guid(ctx.view.roster, ctx.view.data, owner_guid);
            if owned_by_target {
                return SlotValidation {
                    owner: owner_name,
                    status_key: "ready",
                    status_label: slot_status_meta("ready").0.to_owned(),
                    status_tone: slot_status_meta("ready").1,
                };
            }
            return SlotValidation {
                owner: owner_name.clone(),
                status_key: "borrow",
                status_label: format!("从{owner_name}转移"),
                status_tone: slot_status_meta("borrow").1,
            };
        }
        return SlotValidation {
            owner: "未装备".to_owned(),
            status_key: "ready",
            status_label: slot_status_meta("ready").0.to_owned(),
            status_tone: slot_status_meta("ready").1,
        };
    }
    if ctx.warehouse.is_empty() {
        return SlotValidation {
            owner: "未知".to_owned(),
            status_key: "pending",
            status_label: slot_status_meta("pending").0.to_owned(),
            status_tone: slot_status_meta("pending").1,
        };
    }
    let Some(artifact) = ctx
        .warehouse
        .iter()
        .find(|artifact| artifact.instance_guid == binding.instance_guid)
    else {
        return SlotValidation {
            owner: "缺失".to_owned(),
            status_key: "missing",
            status_label: slot_status_meta("missing").0.to_owned(),
            status_tone: slot_status_meta("missing").1,
        };
    };
    let location = artifact.location.as_deref();
    let owner =
        location.map(|location| owner_from_location(ctx.view.roster, ctx.view.data, location));
    if artifact.set_key != binding.set_key || artifact.main_stat_key != binding.main_stat_key {
        return SlotValidation {
            owner: owner.unwrap_or_else(|| "未装备".to_owned()),
            status_key: "mismatch",
            status_label: slot_status_meta("mismatch").0.to_owned(),
            status_tone: slot_status_meta("mismatch").1,
        };
    }
    if let Some(location) = location {
        let owned_by_target = preset_owner(ctx.view.roster, preset)
            .is_some_and(|character| character.key == location);
        let owner_name = owner_from_location(ctx.view.roster, ctx.view.data, location);
        if owned_by_target {
            return SlotValidation {
                owner: owner_name,
                status_key: "ready",
                status_label: slot_status_meta("ready").0.to_owned(),
                status_tone: slot_status_meta("ready").1,
            };
        }
        return SlotValidation {
            owner: owner_name.clone(),
            status_key: "borrow",
            status_label: format!("从{owner_name}转移"),
            status_tone: slot_status_meta("borrow").1,
        };
    }
    SlotValidation {
        owner: "未装备".to_owned(),
        status_key: "ready",
        status_label: slot_status_meta("ready").0.to_owned(),
        status_tone: slot_status_meta("ready").1,
    }
}

pub(crate) fn slot_rows_json(preset: &Preset, ctx: &PresetCtx<'_>) -> Vec<Value> {
    Slot::ALL
        .into_iter()
        .map(|slot| {
            let test_id = format!("profile-preset-slot-{}", slot.key());
            let Some(binding) = preset.slot(slot) else {
                return json!({
                    "slotKey": slot.key(),
                    "label": slot.label(),
                    "testId": test_id,
                    "icon": {
                        "kind": "artifact",
                        "setKey": "",
                        "slot": slot.key(),
                        "rarity": 3,
                    },
                    "iconTestId": format!("profile-preset-slot-icon-{}", slot.key()),
                    "setKey": Value::Null,
                    "setName": "空位",
                    "level": Value::Null,
                    "levelLabel": Value::Null,
                    "mainStatKey": Value::Null,
                    "mainStatLabel": "—",
                    "owner": "—",
                    "statusKey": "empty",
                    "statusLabel": "空位保留",
                    "statusTone": "neutral",
                    "statusTestId": format!("profile-preset-slot-status-{}", slot.key()),
                });
            };
            let validation = validate_slot(preset, binding, ctx);
            json!({
                "slotKey": slot.key(),
                "label": slot.label(),
                "testId": test_id,
                "icon": {
                    "kind": "artifact",
                    "setKey": binding.set_key,
                    "slot": slot.key(),
                    "rarity": binding.rarity,
                },
                "iconTestId": format!("profile-preset-slot-icon-{}", slot.key()),
                "setKey": binding.set_key,
                "setName": artifact_name(ctx.view.data, &binding.set_key),
                "level": binding.level,
                "levelLabel": format!("+{}", binding.level),
                "mainStatKey": binding.main_stat_key,
                "mainStatLabel": stat_label(&binding.main_stat_key),
                "owner": validation.owner,
                "statusKey": validation.status_key,
                "statusLabel": validation.status_label,
                "statusTone": validation.status_tone,
                "statusTestId": format!("profile-preset-slot-status-{}", slot.key()),
            })
        })
        .collect()
}

pub(crate) fn slot_editor_owner(
    binding: &PresetSlotBinding,
    owner: &Character,
    ctx_roster: &[Character],
    data: Option<&Data>,
    warehouse: &[ArtifactSnapshotEntry],
    agent_artifacts: Option<&[AgentArtifact]>,
) -> String {
    if let Some(artifacts) = agent_artifacts
        && let Ok(guid) = binding.instance_guid.trim().parse::<u64>()
        && let Some(artifact) = artifacts.iter().find(|artifact| artifact.guid == guid)
    {
        return artifact.equipped_by.map_or_else(
            || "未装备".to_owned(),
            |owner_guid| owner_from_guid(ctx_roster, data, owner_guid),
        );
    }
    if let Some(artifact) = warehouse
        .iter()
        .find(|artifact| artifact.instance_guid == binding.instance_guid)
    {
        return artifact.location.as_deref().map_or_else(
            || "未装备".to_owned(),
            |location| owner_from_location(ctx_roster, data, location),
        );
    }
    display_name(owner, data)
}

pub(crate) fn result_json(index: usize, preset: &Preset) -> Value {
    let Some(result) = preset.result.as_ref() else {
        return Value::Null;
    };
    let slot_rows = Slot::ALL
        .into_iter()
        .map(|slot| {
            let detail = result
                .slots
                .iter()
                .find(|result| result.slot == slot)
                .map_or_else(
                    || "无结果".to_owned(),
                    |result| {
                        if result.detail.trim().is_empty() {
                            result.status.label().to_owned()
                        } else {
                            result.detail.clone()
                        }
                    },
                );
            json!({
                "slotKey": slot.key(),
                "testId": format!(
                    "profile-character-detail-preset-{index}-result-slot-{}",
                    slot.key()
                ),
                "text": format!("{}：{detail}", slot.label()),
            })
        })
        .collect::<Vec<_>>();
    let affected = if result.affected_characters.is_empty() {
        Value::Null
    } else {
        json!({
            "testId": format!("profile-character-detail-preset-{index}-result-affected"),
            "text": format!(
                "受影响角色：{}",
                result.affected_characters.join("、")
            ),
        })
    };
    let conflicts = if !result.conflicts.is_empty() {
        Some(format!(
            "冲突：{}",
            result
                .conflicts
                .iter()
                .map(presets::PresetConflict::description)
                .collect::<Vec<_>>()
                .join("；")
        ))
    } else if result.outcome == WearOutcome::Conflict {
        Some("冲突：同组其他预设冲突，整组放弃，未写入游戏".to_owned())
    } else {
        None
    };
    json!({
        "line": format!("上次穿戴：{}", result.outcome.label()),
        "outcomeKey": result.outcome.key(),
        "testId": format!("profile-character-detail-preset-{index}-result"),
        "slots": slot_rows,
        "affected": affected,
        "conflicts": conflicts.map(|text| json!({
            "testId": format!("profile-character-detail-preset-{index}-result-conflicts"),
            "text": text,
        })),
    })
}

pub(crate) fn wear_picker_json(
    index: usize,
    preset: &Preset,
    ctx: &PresetCtx<'_>,
    wear: &WearState,
) -> Value {
    let targets = ctx
        .view
        .roster
        .iter()
        .enumerate()
        .map(|(target_index, target)| {
            let target_guid = identity(target);
            let name = display_name(target, ctx.view.data);
            let label = if target_guid == preset.character_guid {
                format!("{name}（当前角色）")
            } else {
                name
            };
            json!({
                "identity": target_guid,
                "testId": format!(
                    "profile-character-detail-preset-{index}-wear-target-{target_index}"
                ),
                "label": label,
                "selected": target_guid == wear.target_guid,
                "icon": {
                    "kind": "character",
                    "key": target.key,
                    "configId": target.config_id,
                    "rarity": character_rarity(ctx.view.data, &target.key),
                },
            })
        })
        .collect::<Vec<_>>();
    let valid = ctx
        .view
        .roster
        .iter()
        .find(|target| identity(target) == wear.target_guid)
        .is_some_and(|target| wear_guid(target).is_some());
    json!({
        "testId": format!("profile-character-detail-preset-{index}-wear-picker"),
        "titleTestId": format!(
            "profile-character-detail-preset-{index}-wear-picker-title"
        ),
        "title": "选择穿戴游戏角色",
        "targets": targets,
        "valid": valid,
        "invalidTestId": format!(
            "profile-character-detail-preset-{index}-wear-target-invalid"
        ),
        "invalidText": "游戏角色不属于当前 UID 或缺少游戏内实例编号，无法穿戴。",
        "confirmTestId": format!(
            "profile-character-detail-preset-{index}-wear-confirm"
        ),
        "confirmLabel": "确认穿戴",
        "cancelTestId": format!(
            "profile-character-detail-preset-{index}-wear-cancel"
        ),
        "cancelLabel": "取消穿戴",
    })
}

pub(crate) fn automation_team_json(
    index: usize,
    preset: &Preset,
    ctx: &PresetCtx<'_>,
    owner_name: &str,
) -> Value {
    let candidates = ctx
        .view
        .roster
        .iter()
        .filter(|member| identity(member) != preset.character_guid)
        .enumerate()
        .map(|(member_index, member)| {
            let member_guid = identity(member);
            let selected = preset
                .automation
                .team_members
                .iter()
                .any(|saved| saved.trim() == member_guid);
            let member_name = display_name(member, ctx.view.data);
            json!({
                "identity": member_guid,
                "selected": selected,
                "label": if selected {
                    format!("已选：{member_name}")
                } else {
                    member_name
                },
                "testId": format!(
                    "profile-character-detail-preset-{index}-team-member-{member_index}"
                ),
                "icon": {
                    "kind": "character",
                    "key": member.key,
                    "configId": member.config_id,
                    "rarity": character_rarity(ctx.view.data, &member.key),
                },
            })
        })
        .collect::<Vec<_>>();
    json!({
        "title": "队伍条件",
        "description": format!(
            "「{owner_name}」固定入队；最多再选 {} 名队友。",
            auto_wear::MAX_TEAMMATES
        ),
        "candidates": candidates,
        "emptyText": "暂无其他已拥有角色可选为队友",
        "hasMembers": !preset.automation.team_members.is_empty(),
        "clearLabel": "清空队友（不限制）",
        "clearTestId": format!(
            "profile-character-detail-preset-{index}-team-clear"
        ),
    })
}

pub(crate) fn automation_panel_json(
    index: usize,
    preset: &Preset,
    ctx: &PresetCtx<'_>,
    owner_name: &str,
) -> Value {
    let scene = json!({
        "title": "场景编号条件",
        "currentSceneId": ctx.current_scene_id,
        "addCurrentLabel": format!(
            "加入当前场景（{}）",
            ctx.current_scene_id.unwrap_or_default()
        ),
        "addCurrentTestId": format!(
            "profile-character-detail-preset-{index}-scene-add-current"
        ),
        "currentEmptyText": "当前代理尚未上报场景编号",
        "currentEmptyTestId": format!(
            "profile-character-detail-preset-{index}-scene-current-empty"
        ),
        "inputTestId": format!(
            "profile-character-detail-preset-{index}-scene-input"
        ),
        "inputLabel": "手动输入场景编号",
        "inputPlaceholder": "输入场景编号，如 1001",
        "addLabel": "添加场景",
        "addTestId": format!(
            "profile-character-detail-preset-{index}-scene-add"
        ),
        "chips": preset.automation.scene_ids.iter().map(|scene_id| json!({
            "sceneId": scene_id,
            "label": format!("移除 {scene_id}"),
            "testId": format!(
                "profile-character-detail-preset-{index}-scene-remove-{scene_id}"
            ),
        })).collect::<Vec<_>>(),
    });
    json!({
        "testId": format!("profile-character-detail-preset-{index}-auto-panel"),
        "scene": scene,
        "team": automation_team_json(index, preset, ctx, owner_name),
    })
}

pub(crate) fn preset_card_json(
    index: usize,
    preset: &Preset,
    ctx: &PresetCtx<'_>,
    writable: bool,
    configuring_auto: bool,
    wear: Option<&WearState>,
) -> Value {
    let owner = preset_owner(ctx.view.roster, preset);
    let owner_name = owner.map_or_else(
        || preset.character_name.clone(),
        |character| display_name(character, ctx.view.data),
    );
    let enabled = preset.automation.enabled;
    let global_auto_enabled = ctx.auto_wear.is_enabled();
    let status_text = automation_status_text(enabled, writable, global_auto_enabled);
    let (gate_enabled, gate_reason) = wear_gate(ctx.status, ctx.game_proxy, ctx.view.uid);
    let team_text = team_summary(preset, &owner_name, ctx.view.roster, ctx.view.data);
    let conditions_summary =
        automation_conditions_summary(preset, &owner_name, ctx.view.roster, ctx.view.data);
    json!({
        "index": index,
        "id": preset.id,
        "testId": format!("profile-character-detail-preset-{index}"),
        "name": preset.name,
        "nameTestId": format!("profile-character-detail-preset-{index}-name"),
        "characterIdentity": preset.character_guid,
        "characterKey": owner.map_or_else(String::new, |character| character.key.clone()),
        "characterElementKey": owner
            .and_then(|character| character.element.clone())
            .unwrap_or_else(|| "none".to_owned()),
        "characterName": owner_name,
        "characterRarity": owner
            .map_or(4, |character| character_rarity(ctx.view.data, &character.key).unwrap_or(4)),
        "characterIcon": owner.map_or(Value::Null, |character| {
            character_icon_json(ctx.view.data, character)
        }),
        "setSummary": preset_set_summary(preset, ctx.view.data),
        "slotRows": slot_rows_json(preset, ctx),
        "slots": slot_summary(preset, ctx.view.data, ctx.warehouse),
        "slotsTestId": format!("profile-character-detail-preset-{index}-slots"),
        "slotIcons": preset.slots.iter().map(|binding| json!({
            "slotKey": binding.slot.key(),
            "label": binding.slot.label(),
            "icon": {
                "kind": "artifact",
                "setKey": binding.set_key,
                "slot": binding.slot.key(),
                "rarity": binding.rarity,
            },
        })).collect::<Vec<_>>(),
        "automation": {
            "statusText": status_text,
            "statusTestId": format!("profile-character-detail-preset-{index}-automation"),
            "statusLabel": if enabled { "已开启" } else { "未开启" },
            "enabled": enabled,
            "enabledLabel": if enabled { "已开启" } else { "未开启" },
            "toggleTestId": format!("profile-character-detail-preset-{index}-auto-toggle"),
            "toggleDisabled": !(enabled || writable),
            "scenesText": scene_summary(&preset.automation),
            "scenesTestId": format!("profile-character-detail-preset-{index}-auto-scenes"),
            "teamText": team_text,
            "teamTestId": format!("profile-character-detail-preset-{index}-auto-team"),
            "summaryText": conditions_summary,
            "summaryTestId": format!("profile-character-detail-preset-{index}-auto-summary"),
            "globalEnabled": global_auto_enabled,
            "globalHint": if global_auto_enabled { Value::Null } else { json!("等待首页全局总开关开启") },
            "globalHintTestId": format!("profile-character-detail-preset-{index}-auto-global-hint"),
            "configLabel": if configuring_auto { "收起自动条件" } else { "配置自动条件" },
            "configTestId": format!("profile-character-detail-preset-{index}-auto-config"),
            "configOpen": configuring_auto && writable,
            "panel": if configuring_auto && writable {
                automation_panel_json(index, preset, ctx, &owner_name)
            } else {
                Value::Null
            },
        },
        "result": result_json(index, preset),
        "gateEnabled": gate_enabled,
        "wearTestId": format!("profile-character-detail-preset-{index}-wear"),
        "wearLabel": "一键穿戴",
        "wearDisabledTestId": format!(
            "profile-character-detail-preset-{index}-wear-disabled"
        ),
        "wearDisabledText": format!("穿戴不可用：{gate_reason}"),
        "wearPicker": wear.map(|wear| wear_picker_json(index, preset, ctx, wear)),
        "canEdit": writable,
        "editTestId": format!("profile-character-detail-preset-{index}-edit"),
        "editLabel": "编辑预设",
        "deleteTestId": format!("profile-character-detail-preset-{index}-delete"),
        "deleteLabel": "删除",
    })
}

pub(crate) fn delete_dialog_json(view: &DetailView<'_>, preset: &Preset) -> Value {
    let character_name = owner_name_for(view, preset);
    let preset_name = preset.name.clone();
    json!({
        "presetId": preset.id,
        "title": format!("删除预设「{preset_name}」？"),
        "description": format!(
            "UID {} · 角色 {character_name} · 预设「{preset_name}」。删除后无法恢复，该角色的其他预设与圣遗物仓库记录会保留。",
            view.uid
        ),
        "cancelLabel": "取消",
        "confirmLabel": "确认删除",
        "dialogTestId": "profile-preset-delete-dialog",
        "cancelTestId": "profile-preset-delete-cancel",
        "confirmTestId": "profile-preset-delete-confirm",
    })
}

pub(crate) fn substat_summary(artifact: &ArtifactSnapshotEntry) -> String {
    if artifact.substats.is_empty() {
        return "无".to_owned();
    }
    artifact
        .substats
        .iter()
        .map(|stat| format!("{} +{}", stat_label(&stat.key), stat.value))
        .collect::<Vec<_>>()
        .join("、")
}

pub(crate) fn filtered_artifacts<'a>(
    warehouse: &'a [ArtifactSnapshotEntry],
    picker: &PickerState,
) -> Vec<&'a ArtifactSnapshotEntry> {
    let mut artifacts: Vec<&ArtifactSnapshotEntry> = warehouse
        .iter()
        .filter(|artifact| artifact.slot_key == picker.slot.key())
        .filter(|artifact| {
            picker
                .set_key
                .as_deref()
                .is_none_or(|set_key| artifact.set_key == set_key)
        })
        .collect();
    artifacts.sort_by(|first, second| {
        let by_level = if picker.descending {
            second.level.cmp(&first.level)
        } else {
            first.level.cmp(&second.level)
        };
        by_level
            .then_with(|| second.rarity.cmp(&first.rarity))
            .then_with(|| first.set_key.cmp(&second.set_key))
            .then_with(|| first.instance_guid.cmp(&second.instance_guid))
    });
    artifacts
}

pub(crate) fn picker_json(
    view: &DetailView<'_>,
    warehouse: &[ArtifactSnapshotEntry],
    state: &EditorState,
    picker: &PickerState,
) -> Value {
    let slot = picker.slot;
    let set_keys: BTreeSet<&str> = warehouse
        .iter()
        .filter(|artifact| artifact.slot_key == slot.key())
        .map(|artifact| artifact.set_key.as_str())
        .collect();
    let artifacts = filtered_artifacts(warehouse, picker);
    let current_guid = state
        .slots
        .get(&slot)
        .map(|binding| binding.instance_guid.as_str());
    let mut filters = vec![json!({
        "setKey": Value::Null,
        "label": "全部套装",
        "active": picker.set_key.is_none(),
        "testId": "profile-preset-picker-filter-all",
    })];
    for (index, set_key) in set_keys.iter().enumerate() {
        filters.push(json!({
            "setKey": set_key,
            "label": artifact_name(view.data, set_key),
            "active": picker.set_key.as_deref() == Some(set_key),
            "testId": format!("profile-preset-picker-filter-{index}"),
        }));
    }
    let rows = artifacts
        .iter()
        .enumerate()
        .map(|(index, artifact)| {
            let set_name = artifact_name(view.data, &artifact.set_key);
            let main_stat = stat_label(&artifact.main_stat_key);
            let summary = format!("{set_name} · +{} · 主词条：{main_stat}", artifact.level);
            let substats = format!("副词条：{}", substat_summary(artifact));
            let selected = current_guid == Some(artifact.instance_guid.as_str());
            json!({
                "index": index,
                "containerTestId": format!("profile-preset-picker-artifact-{index}"),
                "summaryTestId": format!("profile-preset-picker-artifact-{index}-summary"),
                "summary": summary,
                "setName": set_name,
                "level": artifact.level,
                "levelLabel": format!("+{}", artifact.level),
                "mainStatLabel": main_stat,
                "substatsLabel": substats,
                "rarity": artifact.rarity,
                "icon": {
                    "kind": "artifact",
                    "setKey": artifact.set_key,
                    "slot": slot.key(),
                    "rarity": artifact.rarity,
                },
                "selectTestId": format!("profile-preset-picker-artifact-{index}-select"),
                "selectLabel": if selected { "已选择" } else { "选择" },
                "selected": selected,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "testId": "profile-preset-picker",
        "titleTestId": "profile-preset-picker-title",
        "title": format!("仓库候选：{}", slot.label()),
        "slotKey": slot.key(),
        "filters": filters,
        "sortTestId": "profile-preset-picker-sort",
        "sortLabel": if picker.descending {
            "等级：从高到低"
        } else {
            "等级：从低到高"
        },
        "closeTestId": "profile-preset-picker-close",
        "closeLabel": "关闭仓库选择",
        "listTestId": "profile-preset-picker-list",
        "listText": if rows.is_empty() {
            "该部位暂无可用圣遗物".to_owned()
        } else {
            format!("共 {} 件可用圣遗物", rows.len())
        },
        "artifacts": rows,
    })
}

pub(crate) fn editor_json(
    view: &DetailView<'_>,
    warehouse: &[ArtifactSnapshotEntry],
    state: &EditorState,
    name: &str,
    agent_artifacts: Option<&[AgentArtifact]>,
) -> Value {
    let owner = view
        .roster
        .iter()
        .find(|character| identity(character) == state.character_guid)
        .unwrap_or(view.character);
    let owner_name = display_name(owner, view.data);
    let action = if state.preset_id.is_some() {
        "编辑圣遗物预设"
    } else {
        "新建圣遗物预设"
    };
    let title = format!("{action} · {owner_name}");
    let slots = Slot::ALL
        .into_iter()
        .map(|slot| {
            let test_id = format!("profile-preset-editor-slot-{}", slot.key());
            let binding = state.slots.get(&slot);
            let (summary, selected, icon, level) = binding.map_or_else(
                || {
                    (
                        format!("{} · 空位", slot.label()),
                        "未绑定圣遗物".to_owned(),
                        Value::Null,
                        Value::Null,
                    )
                },
                |binding| {
                    let owner_label = slot_editor_owner(
                        binding,
                        owner,
                        view.roster,
                        view.data,
                        warehouse,
                        agent_artifacts,
                    );
                    (
                        format!(
                            "{} · {}",
                            slot.label(),
                            artifact_name(view.data, &binding.set_key)
                        ),
                        format!(
                            "{} · 归属：{owner_label}",
                            stat_label(&binding.main_stat_key)
                        ),
                        json!({
                            "kind": "artifact",
                            "setKey": binding.set_key,
                            "slot": slot.key(),
                            "rarity": binding.rarity,
                        }),
                        json!(binding.level),
                    )
                },
            );
            json!({
                "slotKey": slot.key(),
                "label": slot.label(),
                "testId": test_id,
                "active": slot == state.active_slot,
                "summaryTestId": format!("{test_id}-summary"),
                "summary": summary,
                "selectedTestId": format!("{test_id}-selected"),
                "selected": selected,
                "icon": icon,
                "level": level,
                "warehouseTestId": format!("profile-preset-editor-warehouse-{}", slot.key()),
                "warehouseLabel": "替换",
                "currentTestId": format!("profile-preset-editor-current-{}", slot.key()),
                "currentLabel": "填入当前",
                "clearTestId": format!("profile-preset-editor-clear-{}", slot.key()),
                "clearLabel": "设为空位",
            })
        })
        .collect::<Vec<_>>();
    let active_slot = state
        .picker
        .as_ref()
        .map_or(state.active_slot, |picker| picker.slot);
    let picker = state
        .picker
        .as_ref()
        .map(|picker| picker_json(view, warehouse, state, picker));
    json!({
        "title": title,
        "characterName": owner_name,
        "characterIcon": character_icon_json(view.data, owner),
        "activeSlotKey": active_slot.key(),
        "activeSlotLabel": active_slot.label(),
        "nameLabel": "预设名称",
        "namePlaceholder": "例如：深渊输出",
        "nameTestId": "profile-preset-editor-name",
        "name": name,
        "slots": slots,
        "saveTestId": "profile-preset-editor-save",
        "saveLabel": "保存预设",
        "cancelTestId": "profile-preset-editor-cancel",
        "cancelLabel": "取消编辑",
        "picker": picker,
    })
}
