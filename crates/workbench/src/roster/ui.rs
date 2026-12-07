use super::{RosterContext, detail, load};
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Encyclopedia},
    launcher::{INK, MUTED_INK, action_button, button, secondary_button_style},
};
use chrono::DateTime;
use nsh_core::prelude::*;
use std::rc::Rc;

#[expect(
    clippy::too_many_lines,
    reason = "one reactive roster assembles the list, empty states, and the selected character detail"
)]
pub(super) fn section(context: RosterContext) -> View {
    let RosterContext {
        db,
        profile,
        revision,
        encyclopedia,
        open_home,
        open_library,
        game_proxy,
        auto_wear,
    } = context;
    let selected = signal(None::<String>);
    let preset_signals = detail::PresetSignals::new(auto_wear.presets_revision());
    effect(move || {
        profile.get();
        if selected.get_untracked().is_some() {
            selected.set(None);
        }
        preset_signals.reset();
    });
    view().child(dynamic(move || {
        revision.get();
        let Some(uid) = profile.get().active_uid else {
            return no_uid_view(open_home.clone());
        };
        let mut section = view()
            .gap_2()
            .child(
                text(format!("UID {uid} 的已拥有角色"))
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(INK),
            );
        let local_db = match &db {
            Ok(local_db) => local_db,
            Err(error) => return section.child(text(error.clone())),
        };
        match load(local_db, &uid) {
            Ok(Some(roster)) => {
                let count = roster.characters.len();
                section = section
                    .child(text(format!("角色记录：{count} 条")))
                    .child(text("数据来源：内置抓包"))
                    .child(text(format!("来源时间：{}", time(roster.source_ms))))
                    .child(text(format!("本机接收时间：{}", time(roster.received_ms))));
                if count == 0 {
                    section = section.child(text(format!(
                        "UID {uid} 当前同步的已拥有角色为空。下一步：确认游戏内已进入大世界后重新通过「首页」普通启动同步。"
                    )));
                }
                let data = encyclopedia.as_ref().map(Encyclopedia::data);
                if let Some(selected_identity) = selected.get()
                    && let Some(character) = roster
                        .characters
                        .iter()
                        .find(|character| detail::identity(character) == selected_identity)
                {
                    return detail::character(
                        local_db,
                        &uid,
                        character,
                        &roster.characters,
                        data.as_deref(),
                        &open_library,
                        &game_proxy,
                        &auto_wear,
                        encyclopedia.clone(),
                        &preset_signals,
                        move || selected.set(None),
                    );
                }
                for character in &roster.characters {
                    let element = character.element.as_deref().map_or_else(
                        String::new,
                        |value| format!("（{}元素）", detail::element_label(value)),
                    );
                    let link_id = format!(
                        "roster-character-{}-{}",
                        character.key,
                        character.element.as_deref().unwrap_or("none")
                    );
                    let open_id = format!(
                        "roster-character-open-{}-{}",
                        character.key,
                        character.element.as_deref().unwrap_or("none")
                    );
                    let target = data.as_ref().and_then(|data| {
                        data.by_good_key(&character.key)
                            .filter(|entry| entry.category() == EncyclopediaCategory::Characters)
                    });
                    let name = target.zip(data.as_ref()).map_or_else(
                        || character.key.clone(),
                        |(entry, data)| data.name(entry).to_owned(),
                    );
                    let mut row = view().gap_1().child(text(format!(
                        "{name}{element} · 等级 {} · 突破 {} · 命座 {} · 天赋 {}/{}/{}",
                        character.level,
                        character.ascension,
                        character.constellation,
                        character.talent.auto,
                        character.talent.skill,
                        character.talent.burst
                    )));
                    let open_detail = format!("查看{name}详情");
                    let character_identity = detail::identity(character);
                    row = row.child(secondary_button_style(action_button(
                        open_detail,
                        move || {
                            selected.set(Some(character_identity.clone()));
                        },
                    ))
                    .test_id(&open_id));
                    if let Some(target) = target {
                        let open_library = open_library.clone();
                        row = row.child(secondary_button_style(action_button(
                            format!("查看{name}资料"),
                            move || open_library(target),
                        ))
                        .test_id(&link_id));
                    } else {
                        row = row.child(text("暂无对应资料").text_color(MUTED_INK));
                    }
                    section = section.child(row);
                }
                section
            }
            Ok(None) => empty_roster_view(section, &uid, open_home.clone()),
            Err(error) => section.child(text(error)),
        }
    }))
}

fn no_uid_view(open_home: Option<Rc<dyn Fn()>>) -> View {
    let view = view()
        .gap_2()
        .child(text("尚未选择游戏 UID，暂无已拥有角色记录").font_weight(FontWeight::BOLD))
        .child(text(
            "下一步：在上方输入 9 至 10 位游戏 UID 并点击「创建 UID 数据空间」，再前往「首页」点击「普通启动」并登录游戏自动同步已拥有角色。",
        ));
    match open_home {
        Some(open_home) => view.child(button("前往首页", move || open_home())),
        None => view,
    }
}

fn empty_roster_view(section: View, uid: &str, open_home: Option<Rc<dyn Fn()>>) -> View {
    let view = section
        .child(text("已拥有角色尚未同步"))
        .child(text(format!(
            "UID {uid} 暂无已拥有角色记录。下一步：前往「首页」点击「普通启动」并登录游戏，内置抓包会自动同步已拥有角色。"
        )));
    match open_home {
        Some(open_home) => view.child(button("前往首页", move || open_home())),
        None => view,
    }
}

fn time(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).map_or_else(
        || ms.to_string(),
        |t| t.format("%Y-%m-%d %H:%M:%S%.3f UTC").to_string(),
    )
}
