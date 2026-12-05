use super::Character;
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data, EntryRef},
    game_proxy::GameProxyAccess,
    inventory::{EquippedArtifact, equipped_artifacts, stat_label},
    launcher::{MUTED_INK, action_button},
    local_db::LocalDb,
    presets::{self, Preset, Slot},
};
use nsh_base::theme;
use nsh_core::prelude::*;
use std::{collections::BTreeMap, rc::Rc};

/// Returns the stable identity used to scope presets to one character instance.
///
/// The agent-reported GUID is authoritative. Until the game-side agent supplies one, the roster's
/// GOOD key and element keep the two Traveler forms apart without inventing a shared identity.
pub(super) fn identity(character: &Character) -> String {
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

/// Returns the Chinese element name used across the roster and detail views.
pub(super) fn element_label(value: &str) -> &str {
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

struct Description<'a> {
    name: String,
    element: String,
    rarity: String,
    entry: Option<EntryRef>,
    data: Option<&'a Data>,
}

fn describe<'a>(character: &Character, data: Option<&'a Data>) -> Description<'a> {
    let entry = data
        .and_then(|data| data.by_good_key(&character.key))
        .filter(|entry| entry.category() == EncyclopediaCategory::Characters);
    let name = entry.zip(data).map_or_else(
        || character.key.clone(),
        |(entry, data)| data.name(entry).to_owned(),
    );
    let element = character
        .element
        .as_deref()
        .map(element_label)
        .map(str::to_owned)
        .or_else(|| {
            entry
                .zip(data)
                .and_then(|(entry, data)| data.entry(entry).detail_text("elementText"))
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "未知".into());
    let rarity = entry
        .zip(data)
        .and_then(|(entry, data)| data.entry(entry).detail("rarity"))
        .and_then(serde_json::Value::as_u64)
        .map_or_else(|| "未知".into(), |rarity| format!("{rarity} 星"));
    Description {
        name,
        element,
        rarity,
        entry,
        data,
    }
}

pub(super) fn character(
    db: &LocalDb,
    uid: &str,
    character: &Character,
    data: Option<&Data>,
    open_library: &Rc<dyn Fn(EntryRef)>,
    game_proxy: &GameProxyAccess,
    back: impl Fn() + 'static,
) -> View {
    let identity = describe(character, data);
    let proxy_status = game_proxy.status();
    let mut page = view()
        .test_id("profile-character-detail")
        .gap_3()
        .child(action_button("返回已拥有角色", back).test_id("profile-character-detail-back"))
        .child(
            view()
                .gap_1()
                .child(
                    view()
                        .test_id("profile-character-detail-name")
                        .child(text(format!("角色详情：{}", identity.name)))
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    text(format!("UID {uid} · 角色资料快照"))
                        .text_size(px(13.0))
                        .text_color(MUTED_INK),
                ),
        )
        .child(
            view()
                .gap_1()
                .child(labeled(
                    "profile-character-detail-element",
                    format!("元素：{} · 稀有度：{}", identity.element, identity.rarity),
                ))
                .child(labeled(
                    "profile-character-detail-level",
                    format!("等级 {} · 突破 {}", character.level, character.ascension),
                ))
                .child(labeled(
                    "profile-character-detail-constellation",
                    format!("命座 {}", character.constellation),
                ))
                .child(labeled(
                    "profile-character-detail-talents",
                    format!(
                        "天赋 {}/{}/{}",
                        character.talent.auto, character.talent.skill, character.talent.burst
                    ),
                )),
        )
        .child(proxy_section(&proxy_status));
    if let Some(entry) = identity.entry.filter(|_| identity.data.is_some()) {
        let name = identity.name.clone();
        let open_library = open_library.clone();
        page = page.child(
            action_button(format!("查看{name}资料"), move || open_library(entry))
                .test_id("profile-character-detail-library-link")
                .bg(move || theme().secondary),
        );
    }
    page.child(artifacts(db, uid, character, identity.data))
        .child(presets(
            db,
            uid,
            character,
            identity.data,
            proxy_status.writable(),
        ))
}

fn proxy_section(status: &crate::game_proxy::GameProxyStatus) -> View {
    let mut section = view()
        .test_id("profile-character-detail-proxy")
        .gap_1()
        .child(
            text("游戏内代理")
                .text_size(px(13.0))
                .font_weight(FontWeight::BOLD),
        )
        .child(labeled(
            "profile-character-detail-proxy-status",
            format!("状态：{}", status.label()),
        ))
        .child(labeled(
            "profile-character-detail-proxy-detail",
            status.detail(),
        ));
    if let Some(hint) = status.read_only_hint() {
        section = section.child(labeled("profile-character-detail-readonly", hint));
    }
    section
}

fn artifacts(db: &LocalDb, uid: &str, character: &Character, data: Option<&Data>) -> View {
    let mut section = view()
        .test_id("profile-character-detail-artifacts")
        .gap_2()
        .child(text("当前圣遗物（最近快照）").font_weight(FontWeight::BOLD));
    let (captured_at, artifacts, artifact_error) = match equipped_artifacts(db, uid, &character.key)
    {
        Ok(Some(snapshot)) => (Some(snapshot.captured_at), snapshot.artifacts, None),
        Ok(None) => (None, Vec::new(), None),
        Err(error) => (None, Vec::new(), Some(error)),
    };
    let by_slot: BTreeMap<&str, &EquippedArtifact> = artifacts
        .iter()
        .map(|artifact| (artifact.slot_key.as_str(), artifact))
        .collect();
    if let Some(error) = artifact_error {
        section = section.child(text(format!("无法读取圣遗物快照：{error}")));
    } else if let Some(captured_at) = captured_at {
        section = section.child(labeled(
            "profile-character-detail-artifact-time",
            format!("采集时间：{captured_at}"),
        ));
    } else {
        section = section.child(labeled(
            "profile-character-detail-artifact-empty",
            "暂无包含圣遗物的背包快照",
        ));
    }
    for slot in Slot::ALL {
        let test_id = format!("profile-character-detail-artifact-{}", slot.key());
        let content = by_slot.get(slot.key()).map_or_else(
            || format!("{} · 空位", slot.label()),
            |artifact| {
                format!(
                    "{} · {} · +{} · {}",
                    slot.label(),
                    artifact_name(data, &artifact.set_key),
                    artifact.level,
                    stat_label(&artifact.main_stat_key)
                )
            },
        );
        section = section.child(labeled(&test_id, content));
    }
    section
}

fn presets(
    db: &LocalDb,
    uid: &str,
    character: &Character,
    data: Option<&Data>,
    writable: bool,
) -> View {
    let section = view()
        .test_id("profile-character-detail-presets")
        .gap_2()
        .child(text("圣遗物预设").font_weight(FontWeight::BOLD));
    match presets::list_character_presets(db, uid, &identity(character)) {
        Ok(presets) if presets.is_empty() => section.child(
            view()
                .test_id("profile-character-detail-preset-empty")
                .gap_1()
                .child(text("暂无圣遗物预设"))
                .child(text(
                    "预设会按五件圣遗物保存部位绑定；空位在穿戴时保留该部位当前装备。",
                ))
                .child(
                    view()
                        .test_id("profile-character-detail-preset-create")
                        .px_3()
                        .py_2()
                        .rounded(px(8.0))
                        .bg(move || theme().secondary)
                        .child(text(if writable {
                            "新建圣遗物预设（后续版本开放）"
                        } else {
                            "新建圣遗物预设（代理未连接，只读）"
                        }))
                        .text_color(MUTED_INK),
                ),
        ),
        Ok(presets) => section.children(
            presets
                .iter()
                .enumerate()
                .map(|(index, preset)| preset_card(index, preset, data)),
        ),
        Err(error) => section.child(text(format!("无法读取圣遗物预设：{error}"))),
    }
}

fn preset_card(index: usize, preset: &Preset, data: Option<&Data>) -> View {
    let mut card = view()
        .test_id(&format!("profile-character-detail-preset-{index}"))
        .gap_1()
        .p(px(12.0))
        .rounded(px(8.0))
        .bg(move || theme().secondary)
        .child(
            view()
                .test_id(&format!("profile-character-detail-preset-{index}-name"))
                .child(text(preset.name.clone()))
                .font_weight(FontWeight::BOLD),
        )
        .child(labeled(
            &format!("profile-character-detail-preset-{index}-slots"),
            slot_summary(preset, data),
        ))
        .child(labeled(
            &format!("profile-character-detail-preset-{index}-automation"),
            if preset.automation.enabled {
                "自动换装：已开启"
            } else {
                "自动换装：未开启"
            },
        ));
    if let Some(result) = &preset.result {
        card = card.child(labeled(
            &format!("profile-character-detail-preset-{index}-result"),
            format!("上次穿戴：{}", result.outcome.label()),
        ));
    }
    card
}

fn slot_summary(preset: &Preset, data: Option<&Data>) -> String {
    Slot::ALL
        .into_iter()
        .map(|slot| match preset.slot(slot) {
            Some(binding) => format!(
                "{}：{} +{} {}",
                slot.label(),
                artifact_name(data, &binding.set_key),
                binding.level,
                stat_label(&binding.main_stat_key)
            ),
            None => format!("{}：空位", slot.label()),
        })
        .collect::<Vec<_>>()
        .join(" ｜ ")
}

fn artifact_name(data: Option<&Data>, set_key: &str) -> String {
    data.and_then(|data| data.by_good_key(set_key))
        .filter(|entry| entry.category() == EncyclopediaCategory::Artifacts)
        .zip(data)
        .map_or_else(
            || set_key.to_owned(),
            |(entry, data)| data.name(entry).to_owned(),
        )
}

fn labeled(test_id: &str, content: impl Into<String>) -> View {
    view().test_id(test_id).child(text(content.into()))
}
