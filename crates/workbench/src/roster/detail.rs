use super::Character;
use crate::error_text::{danger, local_db, notice_banner};
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data, Encyclopedia, EntryRef},
    game_proxy::GameProxyAccess,
    image_cache::{ImageCache, ImageCategory, Placeholder},
    inventory::{EquippedArtifact, equipped_artifacts, stat_label},
    local_db::LocalDb,
    presets::{Slot, auto_wear::AutoWearSession},
};
use genshin_go_ui::components::{action_button, action_row, tone_badge};
use genshin_go_ui::icons;
use genshin_go_ui::tokens::Tone;
use genshin_go_ui::typography::{card_heading, control_text, detail_title, item_title, muted_text};
use nsh_core::prelude::*;
use std::{collections::BTreeMap, rc::Rc};

mod preset_editor;
pub(in crate::roster) use preset_editor::PresetSignals;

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

/// Returns the localized Traveler name for one captured config ID.
///
/// The typed pack unifies both Travelers under the generic `旅行者`, while the
/// roster still knows which body the player owns.
fn traveler_name(config_id: Option<&str>) -> &'static str {
    match config_id {
        Some("10000005") => "空",
        Some("10000007") => "荧",
        _ => "旅行者",
    }
}

fn describe<'a>(character: &Character, data: Option<&'a Data>) -> Description<'a> {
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
                .map(crate::encyclopedia::ui::element_label)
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
        data,
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one character detail assembles its snapshot, library link, proxy state, and preset editor"
)]
pub(super) fn character(
    db: &LocalDb,
    uid: &str,
    character: &Character,
    roster: &[Character],
    roster_source_ms: i64,
    data: Option<&Data>,
    images: Option<&ImageCache>,
    open_library: &Rc<dyn Fn(EntryRef)>,
    game_proxy: &GameProxyAccess,
    auto_wear: &AutoWearSession,
    encyclopedia: Option<Encyclopedia>,
    preset_signals: &PresetSignals,
    open_home: Option<Rc<dyn Fn()>>,
    back: impl Fn() + 'static,
) -> View {
    let identity = describe(character, data);
    let avatar_url = identity.entry.zip(identity.data).and_then(|(entry, data)| {
        crate::item_icon::character_icon_url(data, entry, character.config_id.as_deref())
    });
    let avatar_placeholder = identity.entry.zip(identity.data).map_or_else(
        || Placeholder::new(ImageCategory::Character),
        |(entry, data)| crate::item_icon::placeholder_for_entry(data, entry),
    );
    let proxy_status = game_proxy.status();
    let mut page = view()
        .test_id("profile-character-detail")
        .gap_3()
        .child(action_button("返回已拥有角色", back).test_id("profile-character-detail-back"))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    crate::item_icon::IconSlot {
                        images,
                        url: avatar_url,
                        placeholder: avatar_placeholder,
                        fallback_icon: icons::USER,
                        size: 72.0,
                        test_id: "profile-character-detail-icon".to_owned(),
                        image_test_id: None,
                        placeholder_test_id: None,
                    }
                    .view(),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            view()
                                .test_id("profile-character-detail-name")
                                .child(detail_title(format!("角色详情：{}", identity.name))),
                        )
                        .child(muted_text(format!("UID {uid} · 已拥有角色快照")).tabular_nums()),
                ),
        )
        .child(super::ui::snapshot_status(
            "profile-character-detail-status-strip",
            "profile-character-detail-resync",
            "内置抓包",
            roster_source_ms,
            open_home,
        ))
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
            action_row().child(
                action_button(format!("查看{name}资料"), move || {
                    open_library(entry);
                })
                .test_id("profile-character-detail-library-link"),
            ),
        );
    }
    page.child(artifacts(
        db,
        uid,
        character,
        identity.data,
        images,
        preset_signals,
    ))
    .child(preset_editor::section(
        db,
        uid,
        character,
        roster,
        encyclopedia,
        game_proxy,
        auto_wear,
        preset_signals,
    ))
}

fn proxy_section(status: &crate::game_proxy::GameProxyStatus) -> View {
    let mut section = view()
        .test_id("profile-character-detail-proxy")
        .gap_1()
        .child(card_heading("游戏内代理"))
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

#[expect(
    clippy::too_many_lines,
    reason = "one artifact section keeps the snapshot status, five slot rows, and refreshed equipment together"
)]
fn artifacts(
    db: &LocalDb,
    uid: &str,
    character: &Character,
    data: Option<&Data>,
    images: Option<&ImageCache>,
    signals: &PresetSignals,
) -> View {
    let mut section = view()
        .test_id("profile-character-detail-artifacts")
        .gap_2()
        .child(card_heading("当前圣遗物（最近快照）"));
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
    let snapshot_available = captured_at.is_some();
    if let Some(error) = artifact_error {
        section = section.child(notice_banner(&danger(format!(
            "无法读取圣遗物快照：{}",
            local_db(&error)
        ))));
    } else if let Some(captured_at) = captured_at {
        let time = crate::profile::snapshot_time_from_raw(&captured_at);
        let content = time.as_ref().map_or_else(
            || {
                format!(
                    "采集时间：{}",
                    crate::inventory::archive::CaptureTime::format_display(&captured_at)
                )
            },
            |time| format!("采集时间：{} · {}", time.display, time.relative),
        );
        let mut row = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(labeled("profile-character-detail-artifact-time", content));
        if time.as_ref().is_some_and(|time| time.stale) {
            row = row.child(tone_badge("数据已过期", Tone::Warning));
        }
        section = section.child(row);
    } else {
        section = section.child(labeled(
            "profile-character-detail-artifact-empty",
            "暂无包含圣遗物的背包快照",
        ));
    }
    if snapshot_available {
        for slot in Slot::ALL {
            let test_id = format!("profile-character-detail-artifact-{}", slot.key());
            let Some(artifact) = by_slot.get(slot.key()) else {
                section = section.child(labeled(&test_id, format!("{} · 空位", slot.label())));
                continue;
            };
            let content = format!(
                "{} · {} · +{} · {}",
                slot.label(),
                artifact_name(data, &artifact.set_key),
                artifact.level,
                stat_label(&artifact.main_stat_key)
            );
            let entry = data.and_then(|data| {
                crate::item_icon::resolve_item_entry(
                    data,
                    EncyclopediaCategory::ArtifactSets,
                    &artifact.set_key,
                )
            });
            let url = entry.zip(data).and_then(|(entry, data)| {
                crate::item_icon::entry_icon_url_for_slot(data, entry, Some(slot.key()))
            });
            let placeholder = entry.zip(data).map_or_else(
                || Placeholder::new(ImageCategory::Artifact).with_rarity(artifact.rarity),
                |(entry, data)| crate::item_icon::placeholder_for_entry(data, entry),
            );
            section = section.child(
                view()
                    .test_id(&test_id)
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        crate::item_icon::IconSlot {
                            images,
                            url,
                            placeholder,
                            fallback_icon: icons::GEM,
                            size: 28.0,
                            test_id: format!(
                                "profile-character-detail-artifact-icon-{}",
                                slot.key()
                            ),
                            image_test_id: None,
                            placeholder_test_id: None,
                        }
                        .view(),
                    )
                    .child(control_text(content).tabular_nums()),
            );
        }
    }
    if let Some(refreshed) = signals
        .refreshed()
        .filter(|refreshed| refreshed.character_guid == identity(character))
    {
        section = section.child(item_title("穿戴后实时装备")).children(
            crate::game_proxy::protocol::ArtifactSlot::ALL
                .into_iter()
                .map(|slot| {
                    let content = refreshed
                        .slots
                        .iter()
                        .find(|equipped| equipped.slot == slot)
                        .map_or_else(
                            || format!("{} · 空位", slot.label()),
                            |_| format!("{} · 已装备", slot.label()),
                        );
                    labeled(
                        &format!("profile-character-detail-refreshed-{}", slot.key()),
                        content,
                    )
                }),
        );
    }
    section
}

pub(super) fn artifact_name(data: Option<&Data>, set_key: &str) -> String {
    data.and_then(|data| {
        crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::ArtifactSets, set_key)
    })
    .zip(data)
    .map_or_else(
        || "未识别的圣遗物".to_owned(),
        |(entry, data)| data.name(entry).to_owned(),
    )
}

pub(super) fn labeled(test_id: &str, content: impl Into<String>) -> View {
    view()
        .test_id(test_id)
        .child(control_text(content.into()).tabular_nums())
}
