use super::{RosterContext, detail, load};
use crate::encyclopedia::Category as EncyclopediaCategory;
use crate::error_text::{danger, notice_banner};
use crate::profile::snapshot_time;
use genshin_go_ui::components::{
    IconSize, action_button, card_button, empty_state, icon_svg, primary_button, tone_badge,
};
use genshin_go_ui::icons;
use genshin_go_ui::spacing::{RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3};
use genshin_go_ui::tokens::{BORDER, CARD, MUTED_INK, Tone};
use genshin_go_ui::typography::{body_text, card_heading, meta_text, tabular_value};
use nsh_core::prelude::*;
use std::rc::Rc;

#[cfg(test)]
mod tests;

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
        image_cache,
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
                    .child(card_heading("已拥有角色"))
                    .child(notice_banner(&danger(error)));
            }
        };
        match load(local_db, &uid) {
            Ok(Some(roster)) => {
                if roster.characters.is_empty() {
                    return empty_roster_view(&uid, open_home.clone());
                }
                let data = encyclopedia
                    .as_ref()
                    .and_then(|encyclopedia| encyclopedia.data().ok());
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
                        roster.source_ms,
                        data.as_deref(),
                        image_cache.as_ref(),
                        &open_library,
                        &game_proxy,
                        &auto_wear,
                        encyclopedia.clone(),
                        &preset_signals,
                        open_home.clone(),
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
                        let open_id = format!(
                            "roster-character-open-{}-{}",
                            character.key,
                            character.element.as_deref().unwrap_or("none")
                        );
                        let target = data.as_ref().and_then(|data| {
                            crate::item_icon::resolve_item_entry(
                                data,
                                EncyclopediaCategory::Characters,
                                &character.key,
                            )
                        });
                        let name = target.zip(data.as_ref()).map_or_else(
                            || character.key.clone(),
                            |(entry, data)| data.name(entry).to_owned(),
                        );
                        let icon_url = target.zip(data.as_deref()).and_then(|(entry, data)| {
                            crate::item_icon::character_icon_url(
                                data,
                                entry,
                                character.config_id.as_deref(),
                            )
                        });
                        let icon_placeholder = target.zip(data.as_deref()).map_or_else(
                            || {
                                crate::image_cache::Placeholder::new(
                                    crate::image_cache::ImageCategory::Character,
                                )
                            },
                            |(entry, data)| crate::item_icon::placeholder_for_entry(data, entry),
                        );
                        let icon_id = format!(
                            "roster-character-icon-{}-{}",
                            character.key,
                            character.element.as_deref().unwrap_or("none")
                        );
                        let label = format!("查看详情：{name}");
                        card_button({
                            let character_identity = detail::identity(character);
                            move || selected.set(Some(character_identity.clone()))
                        })
                        .test_id(&open_id)
                        .label(label)
                        .flex_1()
                        .min_w(px(240.0))
                        .max_w(px(340.0))
                        .child(
                            view()
                                .w_full()
                                .min_w(px(0.0))
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    crate::item_icon::IconSlot {
                                        images: image_cache.as_ref(),
                                        url: icon_url,
                                        placeholder: icon_placeholder,
                                        fallback_icon: icons::USER,
                                        size: 44.0,
                                        test_id: icon_id,
                                        image_test_id: None,
                                        placeholder_test_id: None,
                                    }
                                    .view(),
                                )
                                .child(card_heading(name).flex_1().min_w(px(0.0)).truncate())
                                .child(if element.is_empty() {
                                    view().into_element()
                                } else {
                                    tone_badge(format!("{element}元素"), Tone::Accent)
                                        .into_element()
                                }),
                        )
                        .child(
                            body_text(format!(
                                "等级 {} · 突破 {} · 命座 {}",
                                character.level, character.ascension, character.constellation
                            ))
                            .tabular_nums(),
                        )
                        .child(
                            meta_text(format!(
                                "天赋 {}/{}/{}",
                                character.talent.auto,
                                character.talent.skill,
                                character.talent.burst
                            ))
                            .tabular_nums(),
                        )
                        .child(view().flex_1())
                        .child(
                            view()
                                .w_full()
                                .min_w(px(0.0))
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(meta_text("查看详情"))
                                .child(
                                    icon_svg(icons::ARROW_RIGHT, IconSize::Small)
                                        .text_color(MUTED_INK),
                                ),
                        )
                    })
                    .collect::<Vec<_>>();
                view()
                    .test_id("roster-list")
                    .gap_3()
                    .child(card_heading("已拥有角色"))
                    .child(snapshot_status(
                        "roster-status-strip",
                        "roster-status-resync",
                        "内置抓包",
                        roster.source_ms,
                        open_home.clone(),
                    ))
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
            Ok(None) => empty_roster_view(&uid, open_home.clone()),
            Err(error) => view()
                .gap_3()
                .child(card_heading("已拥有角色"))
                .child(notice_banner(&danger(error))),
        }
    }))
}

/// Builds the grouped snapshot bar shared by the roster list and character detail views.
pub(super) fn snapshot_status(
    test_id: &'static str,
    resync_test_id: &'static str,
    source: &'static str,
    captured_ms: i64,
    open_home: Option<Rc<dyn Fn()>>,
) -> View {
    let time = snapshot_time(captured_ms);
    let stale = time.as_ref().is_some_and(|time| time.stale);
    let mut details = view()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_3));
    if stale {
        details = details.child(tone_badge("数据已过期", Tone::Warning));
    }
    details = details.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(SPACE_1))
            .child(meta_text("来源"))
            .child(body_text(source)),
    );
    details = details.child(match &time {
        Some(time) => view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_1))
            .child(meta_text("上次采集"))
            .child(tabular_value(time.display.clone()))
            .child(meta_text(time.relative.clone()).tabular_nums()),
        None => view()
            .flex_row()
            .items_center()
            .gap(px(SPACE_1))
            .child(meta_text("上次采集"))
            .child(body_text("未知时间")),
    });
    let strip = view()
        .test_id(test_id)
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(SPACE_3))
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .rounded(px(RADIUS_CONTROL))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(details);
    match open_home {
        Some(open_home) => strip
            .child(action_button("前往首页重新同步", move || open_home()).test_id(resync_test_id)),
        None => strip,
    }
}

fn no_uid_view(open_home: Option<Rc<dyn Fn()>>) -> View {
    empty_state(
        "尚未选择游戏 UID，暂无已拥有角色记录",
        "下一步：前往「首页」点击「启动游戏」并登录游戏，内置抓包会自动同步已拥有角色；如需创建或切换游戏 UID，请先在「账号管理」完成设置。",
        open_home.map(|open_home| {
            primary_button("前往首页", move || open_home()).test_id("roster-no-uid-cta")
        }),
    )
    .test_id("roster-no-uid-state")
}

fn empty_roster_view(_uid: &str, open_home: Option<Rc<dyn Fn()>>) -> View {
    let empty = empty_state(
        "已拥有角色尚未同步",
        "当前游戏 UID 暂无已拥有角色记录。下一步：前往「首页」点击「启动游戏」并登录游戏，内置抓包会自动同步已拥有角色。同步完成后，每个角色会显示为一张卡片，并保留详情与资料库入口。",
        open_home.map(|open_home| {
            primary_button("前往首页", move || open_home()).test_id("roster-empty-cta")
        }),
    )
    .test_id("roster-empty-state");
    view()
        .gap_3()
        .child(card_heading("已拥有角色"))
        .child(empty)
}
