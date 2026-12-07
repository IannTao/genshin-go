use super::{RosterContext, detail, load};
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Encyclopedia},
    launcher::{
        BODY_INK, INK, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK, action_button, button,
        card_heading, card_surface, secondary_button_style, status_strip,
    },
};
use chrono::DateTime;
use nsh_core::prelude::*;
use std::rc::Rc;

#[expect(
    clippy::too_many_lines,
    reason = "one reactive roster assembles the status strip, card grid, empty states, and selected detail"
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
        let local_db = match &db {
            Ok(local_db) => local_db,
            Err(error) => {
                return view()
                    .gap_3()
                    .child(card_heading(format!("UID {uid} 的已拥有角色")))
                    .child(card_surface().child(text(error.clone())));
            }
        };
        match load(local_db, &uid) {
            Ok(Some(roster)) => {
                let count = roster.characters.len();
                let strip = status_strip([
                    ("UID".into(), uid.clone().into()),
                    ("数据来源".into(), "内置抓包".into()),
                    ("来源时间".into(), time(roster.source_ms).into()),
                    ("条目".into(), format!("{count} 条").into()),
                ]);
                if count == 0 {
                    return empty_roster_view(&uid, strip, open_home.clone());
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
                let cards = roster
                    .characters
                    .iter()
                    .map(|character| {
                        let element = character
                            .element
                            .as_deref()
                            .map_or_else(String::new, |value| {
                                detail::element_label(value).to_owned()
                            });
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
                            data.by_good_key(&character.key).filter(|entry| {
                                entry.category() == EncyclopediaCategory::Characters
                            })
                        });
                        let name = target.zip(data.as_ref()).map_or_else(
                            || character.key.clone(),
                            |(entry, data)| data.name(entry).to_owned(),
                        );
                        let mut actions = view().flex_row().flex_wrap().gap_2().child(
                            secondary_button_style(action_button("查看详情", {
                                let character_identity = detail::identity(character);
                                move || selected.set(Some(character_identity.clone()))
                            }))
                            .test_id(&open_id),
                        );
                        if let Some(target) = target {
                            let open_library = open_library.clone();
                            actions = actions.child(
                                secondary_button_style(action_button("查看资料", move || {
                                    open_library(target);
                                }))
                                .test_id(&link_id),
                            );
                        } else {
                            actions = actions.child(
                                text("暂无对应资料")
                                    .text_size(px(12.0))
                                    .text_color(MUTED_INK),
                            );
                        }
                        card_surface()
                            .flex_1()
                            .min_w(px(240.0))
                            .max_w(px(342.0))
                            .child(
                                view()
                                    .w_full()
                                    .min_w(px(0.0))
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        text(name)
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .text_size(px(16.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(INK)
                                            .truncate(),
                                    )
                                    .child(if element.is_empty() {
                                        view().into_element()
                                    } else {
                                        view()
                                            .flex_shrink_0()
                                            .px(px(8.0))
                                            .py(px(2.0))
                                            .rounded_full()
                                            .bg(NAV_ACTIVE_BG)
                                            .child(
                                                text(format!("{element}元素"))
                                                    .text_size(px(12.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(NAV_ACTIVE_INK),
                                            )
                                            .into_element()
                                    }),
                            )
                            .child(
                                text(format!(
                                    "等级 {} · 突破 {} · 命座 {}",
                                    character.level, character.ascension, character.constellation
                                ))
                                .text_size(px(13.0))
                                .text_color(BODY_INK),
                            )
                            .child(
                                text(format!(
                                    "天赋 {}/{}/{}",
                                    character.talent.auto,
                                    character.talent.skill,
                                    character.talent.burst
                                ))
                                .text_size(px(12.0))
                                .text_color(MUTED_INK)
                                .tabular_nums(),
                            )
                            .child(view().flex_1())
                            .child(actions)
                    })
                    .collect::<Vec<_>>();
                view()
                    .test_id("roster-list")
                    .gap_3()
                    .child(
                        view()
                            .w_full()
                            .min_w(px(0.0))
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(card_heading(format!("UID {uid} 的已拥有角色")))
                            .child(quiet_count(count)),
                    )
                    .child(
                        view()
                            .w_full()
                            .min_w(px(0.0))
                            .flex_row()
                            .flex_wrap()
                            .gap_3()
                            .child(
                                text(format!("角色记录：{count} 条"))
                                    .text_size(px(13.0))
                                    .text_color(MUTED_INK)
                                    .tabular_nums(),
                            )
                            .child(
                                text("数据来源：内置抓包")
                                    .text_size(px(13.0))
                                    .text_color(MUTED_INK),
                            ),
                    )
                    .child(strip)
                    .child(
                        view()
                            .w_full()
                            .min_w(px(0.0))
                            .flex_row()
                            .flex_wrap()
                            .items_stretch()
                            .gap_3()
                            .children(cards),
                    )
            }
            Ok(None) => empty_roster_view(
                &uid,
                status_strip([
                    ("UID".into(), uid.clone().into()),
                    ("数据来源".into(), "内置抓包".into()),
                    ("条目".into(), "0 条".into()),
                ]),
                open_home.clone(),
            ),
            Err(error) => view()
                .gap_3()
                .child(card_heading(format!("UID {uid} 的已拥有角色")))
                .child(card_surface().child(text(error))),
        }
    }))
}

fn quiet_count(count: usize) -> View {
    view()
        .flex_shrink_0()
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .bg(NAV_ACTIVE_BG)
        .child(
            text(format!("{count} 条"))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(NAV_ACTIVE_INK)
                .tabular_nums(),
        )
}

fn no_uid_view(open_home: Option<Rc<dyn Fn()>>) -> View {
    let view = view()
        .gap_2()
        .child(
            text("尚未选择游戏 UID，暂无已拥有角色记录")
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(INK),
        )
        .child(text(
            "下一步：在上方输入 9 至 10 位游戏 UID 并点击「创建 UID 数据空间」，再前往「首页」点击「普通启动」并登录游戏自动同步已拥有角色。",
        ))
        .child(
            text("角色列表会以卡片网格展示名字、元素、等级、突破、命座与天赋。")
                .text_size(px(13.0))
                .text_color(MUTED_INK),
        );
    match open_home {
        Some(open_home) => view.child(button("前往首页", move || open_home())),
        None => view,
    }
}

fn empty_roster_view(uid: &str, strip: View, open_home: Option<Rc<dyn Fn()>>) -> View {
    let mut empty = card_surface()
        .child(
            text("已拥有角色尚未同步")
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(INK),
        )
        .child(text(format!(
            "UID {uid} 暂无已拥有角色记录。下一步：前往「首页」点击「普通启动」并登录游戏，内置抓包会自动同步已拥有角色。"
        )))
        .child(
            text("同步完成后，每个角色会显示为一张卡片，并保留详情与资料库入口。")
                .text_size(px(13.0))
                .text_color(MUTED_INK),
        );
    if let Some(open_home) = open_home {
        empty = empty.child(button("前往首页", move || open_home()));
    }
    view()
        .gap_3()
        .child(card_heading(format!("UID {uid} 的已拥有角色")))
        .child(strip)
        .child(empty)
}

fn time(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).map_or_else(
        || ms.to_string(),
        |t| t.format("%Y-%m-%d %H:%M:%S%.3f UTC").to_string(),
    )
}
