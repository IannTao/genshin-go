use super::{Service, Settings, SourceRoute, Sync, detail, store};
use crate::encyclopedia::{Category as EncyclopediaCategory, Encyclopedia, EntryRef};
use crate::launcher::{button, selectable_button};
use chrono::DateTime;
use nsh_base::theme;
use nsh_core::{
    element::{input, pick_paths},
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};
use std::{path::PathBuf, rc::Rc};

fn port(value: &str) -> Result<u16, String> {
    value
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|p| *p > 0)
        .ok_or_else(|| "本机端口须为 1 至 65535".into())
}

fn field(id: &'static str, label: &'static str, value: Signal<String>) -> impl IntoElement {
    input()
        .test_id(id)
        .label(label)
        .placeholder(label)
        .h_10()
        .px_3()
        .bg(move || theme().secondary)
        .value(move || value.get())
        .on_change(move |s: &str| value.set(s.to_owned()))
}

fn switch_source(
    sync: &Sync,
    route: Signal<SourceRoute>,
    message: Signal<String>,
    source: SourceRoute,
) {
    let result = sync.db().and_then(|db| {
        if source == SourceRoute::ExternalScanner && Settings::load(db)?.is_none() {
            return Err("请先保存 GGScanner 扫描设置后再选择 GGScanner 启动同步来源".into());
        }
        source.save(db)
    });
    if result.is_ok() {
        route.set(source);
    }
    let success = match source {
        SourceRoute::BuiltInCapture => "已切换到内置抓包来源",
        SourceRoute::ExternalScanner => "已切换到 GGScanner 启动同步来源",
    };
    message.set(result.map_or_else(|error| error, |()| success.into()));
}

fn source_selector(
    sync: Rc<Sync>,
    route: Signal<SourceRoute>,
    message: Signal<String>,
) -> impl IntoElement {
    let select_builtin = sync.clone();
    let select_external = sync;
    view()
        .gap_2()
        .child(text("同步来源").font_weight(FontWeight::BOLD))
        .child(text(move || format!("当前来源：{}", route.get().label())))
        .child(text(
            "内置抓包为默认来源。外部 GGScanner 仅在过渡期作为兜底，真实版本验证通过后另行移除。",
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(selectable_button(
                    "scanner-source-builtin",
                    "内置抓包（默认）",
                    move || route.get() == SourceRoute::BuiltInCapture,
                    move || {
                        switch_source(
                            select_builtin.as_ref(),
                            route,
                            message,
                            SourceRoute::BuiltInCapture,
                        );
                    },
                ))
                .child(selectable_button(
                    "scanner-source-external",
                    "GGScanner 启动同步（兜底）",
                    move || route.get() == SourceRoute::ExternalScanner,
                    move || {
                        switch_source(
                            select_external.as_ref(),
                            route,
                            message,
                            SourceRoute::ExternalScanner,
                        );
                    },
                )),
        )
}

impl Sync {
    pub(crate) fn settings(self: &Rc<Self>) -> View {
        let settings = self.db().and_then(Settings::load);
        let route = signal(
            self.db()
                .and_then(SourceRoute::load)
                .unwrap_or(SourceRoute::BuiltInCapture),
        );
        let message = signal(settings.as_ref().err().cloned().unwrap_or_default());
        let saved = settings.ok().flatten();
        let enabled = signal(saved.is_some());
        let program = signal(
            saved
                .as_ref()
                .map_or_else(String::new, |s| s.program.display().to_string()),
        );
        let port_text = signal(saved.map_or(8765, |s| s.port).to_string());
        let save = self.clone();
        let disable = self.clone();
        let owner = Owner::current();
        view().gap_2()
            .child(text("已拥有角色同步").font_weight(FontWeight::BOLD))
            .child(source_selector(self.clone(), route, message))
            .child(text(move || {
                if enabled.get() {
                    "GGScanner 兜底设置：已保存"
                } else {
                    "GGScanner 兜底设置：未保存"
                }
            }))
            .child(text("兼容 GGScanner v2026.11.15 Windows 抓包版。扫描器需要管理员权限，第三方采集工具可能带来游戏账号风险。"))
            .child(text("在 GGScanner 中选择原神并开启「持续同步（抓包）」。保存设置后，普通启动会复用已有服务，或尝试打开扫描器并等待服务就绪。"))
            .child(field("scanner-program", "GGScanner.exe 路径", program))
            .child(button("选择 GGScanner.exe", move || owner.run(|| {
                let choice = pick_paths(OpenDialog::files().title("选择 GGScanner.exe").filter(FileFilter::new("Windows 程序", ["exe"])));
                spawn(async move {
                    match choice.await {
                        Ok(Some(paths)) => if let Some(path) = paths.first() { program.set(path.display().to_string()); },
                        Ok(None) => (),
                        Err(error) => message.set(error),
                    }
                });
            })))
            .child(text("本机端口"))
            .child(field("scanner-port", "本机端口", port_text))
            .child(view().flex_row().flex_wrap().gap_2()
                .child(button("保存扫描设置", move || {
                    let result = port(&port_text.get_untracked()).and_then(|port| {
                        Settings { program: PathBuf::from(program.get_untracked().trim().trim_matches('"')), port }.save(save.db()?)
                    });
                    if result.is_ok() {
                        enabled.set(true);
                    }
                    message.set(result.map_or_else(|e| e, |()| "已保存扫描设置".into()));
                }))
                .child(button("检查扫描连接", move || {
                    let service = port(&port_text.get_untracked()).and_then(Service::new);
                    message.set("正在检查扫描连接".into());
                    spawn(async move {
                        let result = match service {
                            Ok(service) => service.read().await.map(|r| if r.is_some() { "已连接原神持续同步服务" } else { "已连接持续同步服务，等待游戏登录" }.to_owned()).map_err(super::protocol::ReadError::message),
                            Err(error) => Err(error),
                        };
                        message.set(result.unwrap_or_else(|error| format!("扫描连接检查失败：{error}")));
                    });
                }))
                .child(button("停用 GGScanner 兜底来源", move || {
                    let result = disable.db().and_then(Settings::disable);
                    if result.is_ok() {
                        enabled.set(false);
                        route.set(SourceRoute::BuiltInCapture);
                    }
                    message.set(result.map_or_else(|e| e, |()| "已停用 GGScanner 兜底来源".into()));
                })))
            .child(text(move || message.get()))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one reactive roster assembles the list, empty states, and the selected character detail"
    )]
    pub(crate) fn roster(
        self: &Rc<Self>,
        open_game: impl Fn() + Copy + 'static,
        encyclopedia: Option<Encyclopedia>,
        open_library: Rc<dyn Fn(EntryRef)>,
    ) -> View {
        let sync = self.clone();
        let selected = signal(None::<String>);
        let reset = self.clone();
        effect(move || {
            reset.profile.get();
            if selected.get_untracked().is_some() {
                selected.set(None);
            }
        });
        view().child(dynamic(move || {
            sync.revisions.roster.get();
            let Some(uid) = sync.profile.with(|p| p.active_uid.clone()) else {
                return view()
                    .gap_2()
                    .child(
                        text("尚未选择游戏 UID，暂无已拥有角色记录").font_weight(FontWeight::BOLD),
                    )
                    .child(text(
                        "下一步：在上方输入 9 至 10 位游戏 UID 并点击「创建 UID 数据空间」，再前往「游戏管理」配置扫描设置并通过「首页」普通启动同步已拥有角色。",
                    ))
                    .child(button("前往游戏管理", open_game));
            };
            let db = match sync.db() {
                Ok(db) => db,
                Err(error) => return view().child(text(error)),
            };
            let mut section = view()
                .gap_2()
                .child(text(format!("UID {uid} 的已拥有角色")).font_weight(FontWeight::BOLD));
            match store::roster(db, &uid) {
                Ok(Some(roster)) => {
                    let count = roster.characters.len();
                    section = section
                        .child(text(format!("角色记录：{count} 条")))
                        .child(text(format!("来源路线：{}", roster.route.label())))
                        .child(text(format!("来源时间：{}", time(roster.source))))
                        .child(text(format!("本机接收时间：{}", time(roster.received))));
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
                            db,
                            &uid,
                            character,
                            data.as_deref(),
                            &open_library,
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
                                .filter(|entry| {
                                    entry.category() == EncyclopediaCategory::Characters
                                })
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
                        row = row.child(
                            crate::launcher::action_button(open_detail, move || {
                                selected.set(Some(character_identity.clone()));
                            })
                            .test_id(&open_id)
                            .bg(move || theme().secondary),
                        );
                        if let Some(target) = target {
                            let open_library = open_library.clone();
                            row = row.child(
                                crate::launcher::action_button(
                                    format!("查看{name}资料"),
                                    move || open_library(target),
                                )
                                .test_id(&link_id)
                                .bg(move || theme().secondary),
                            );
                        } else {
                            row = row.child(
                                text("暂无对应资料").text_color(crate::launcher::MUTED_INK),
                            );
                        }
                        section = section.child(row);
                    }
                    section
                }
                Ok(None) => section
                    .child(text("已拥有角色尚未同步"))
                    .child(text(format!(
                        "UID {uid} 暂无已拥有角色记录。下一步：前往「游戏管理」检查并保存扫描设置，再通过「首页」普通启动并登录游戏完成同步。"
                    )))
                    .child(button("前往游戏管理", open_game)),
                Err(error) => section.child(text(error)),
            }
        }))
    }
}

fn time(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).map_or_else(
        || ms.to_string(),
        |t| t.format("%Y-%m-%d %H:%M:%S%.3f UTC").to_string(),
    )
}
