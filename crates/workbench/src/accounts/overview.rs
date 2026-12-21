//! `MiYouShe` account overview state, battle chronicle cache, local metrics fusion, and sidebar summary.

use crate::error_text::{Notice, danger};
use crate::launcher::{MiyoushePort, Page, sidebar::AccountSidebarState};
use crate::local_db::{CommunityGrant, GrantScope, LocalDb};
use crate::profile::Profile;
use crate::role_data::RoleDataRevisions;
use genshin_go_core::miyoushe::game_record::{GameRecordFailure, GameRecordRequest};
use genshin_go_core::model::{AccountProfileCache, UidOverviewMetrics};
use genshin_go_ui::components::{
    IconSize, StatusTone, StyledTooltipProps, action_button, card_surface, circular_avatar,
    empty_state, hairline, icon_button, icon_svg, styled_tooltip, tone_badge,
};
use genshin_go_ui::icons;
use genshin_go_ui::keyboard::register_button;
use genshin_go_ui::spacing::{RADIUS_CONTROL, SPACE_1, SPACE_2};
use genshin_go_ui::tokens::{BUTTON_PRESS_BG, INK, MUTED_INK, NAV_HOVER_BG, Tone};
use genshin_go_ui::typography::{card_heading, control_text, meta_text, muted_text};
use nsh_core::Checked;
use nsh_core::element::{AnyElement, ImageSrc};
use nsh_core::prelude::*;
use std::rc::Rc;

/// Shared reactive state backing both the sidebar account card and the 「账号管理」 overview.
#[derive(Clone)]
pub(crate) struct AccountOverviewSession {
    page_owner: Owner,
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    profile: Signal<Profile>,
    revisions: RoleDataRevisions,
    #[cfg(target_os = "windows")]
    image_cache: Option<crate::image_cache::ImageCache>,
    cached_profile: Signal<Option<AccountProfileCache>>,
    avatar_src: Signal<Option<ImageSrc>>,
    avatar_uri: Signal<Option<String>>,
    avatar_url: Signal<Option<String>>,
    metrics: Signal<UidOverviewMetrics>,
    refreshing: Signal<bool>,
    refresh_notice: Signal<Option<Notice>>,
    uid_masked: Signal<bool>,
    uid_panel_open: Signal<bool>,
    auto_refreshed_key: Signal<Option<String>>,
    generation: Signal<u64>,
}

impl AccountOverviewSession {
    /// Installs reactive effects synchronizing local metrics, cached chronicle data,
    /// avatar loading, and automatic overview fetch.
    pub(crate) fn new(
        db: Result<LocalDb, String>,
        miyoushe: Rc<dyn MiyoushePort>,
        profile: Signal<Profile>,
        revisions: RoleDataRevisions,
        #[cfg(target_os = "windows")] image_cache: Option<crate::image_cache::ImageCache>,
    ) -> Self {
        let session = Self {
            page_owner: Owner::current(),
            db,
            miyoushe,
            profile,
            revisions,
            #[cfg(target_os = "windows")]
            image_cache,
            cached_profile: signal(None),
            avatar_src: signal(None),
            avatar_uri: signal(None),
            avatar_url: signal(None),
            metrics: signal(UidOverviewMetrics::default()),
            refreshing: signal(false),
            refresh_notice: signal(None),
            uid_masked: signal(false),
            uid_panel_open: signal(false),
            auto_refreshed_key: signal(None),
            generation: signal(0),
        };
        session.mount_effects();
        session
    }

    fn mount_effects(&self) {
        let reload = self.clone();
        effect(move || {
            let _ = reload.revisions.wishes.get();
            let _ = reload.revisions.achievements.get();
            let _ = reload.revisions.inventory.get();
            let _ = reload.revisions.roster.get();
            let state = reload.profile.get();
            reload.reload_from_db(&state);
        });

        #[cfg(target_os = "windows")]
        {
            let avatar_loader = self.clone();
            effect(move || {
                let url = avatar_loader
                    .cached_profile
                    .get()
                    .and_then(|cache| cache.avatar_url);
                avatar_loader.sync_avatar_image(url);
            });
        }

        let auto_refresh = self.clone();
        effect(move || {
            let state = auto_refresh.profile.get();
            let Some(account) = state.account else {
                return;
            };
            let key = format!(
                "{}:{}:{}",
                account.account_id, account.uid, account.revision
            );
            if auto_refresh.auto_refreshed_key.get_untracked().as_ref() == Some(&key) {
                return;
            }
            let has_full_profile = auto_refresh
                .db
                .as_ref()
                .ok()
                .and_then(|db| db.load_account_profile_cache(&account.uid).ok().flatten())
                .is_some_and(|cache| cache.nickname.is_some() && cache.updated_at > 0);
            auto_refresh.auto_refreshed_key.set(Some(key));
            if !has_full_profile {
                auto_refresh.refresh_profile(false);
            }
        });
    }

    /// Synchronously reloads cached profile and local snapshot metrics for the active UID.
    pub(crate) fn reload_now(&self) {
        self.reload_from_db(&self.profile.get_untracked());
    }

    fn reload_from_db(&self, state: &Profile) {
        let Ok(db) = self.db.as_ref() else {
            self.cached_profile.set(None);
            self.metrics.set(UidOverviewMetrics::default());
            return;
        };
        let target_uid = target_profile_uid(state);
        let cache = target_uid
            .as_deref()
            .and_then(|uid| db.load_account_profile_cache(uid).ok().flatten());
        self.cached_profile.set(cache);

        let metrics = state
            .active_uid
            .as_deref()
            .and_then(|uid| db.load_uid_overview_metrics(uid).ok())
            .unwrap_or_default();
        self.metrics.set(metrics);
    }

    #[cfg(target_os = "windows")]
    fn sync_avatar_image(&self, next_url: Option<String>) {
        if self.avatar_url.get_untracked() == next_url {
            return;
        }
        self.avatar_url.set(next_url.clone());
        let Some(url) = next_url else {
            self.avatar_src.set(None);
            self.avatar_uri.set(None);
            return;
        };
        let Some(cache) = self.image_cache.clone() else {
            return;
        };
        let avatar_src_signal = self.avatar_src;
        let avatar_path_signal = self.avatar_uri;
        let avatar_url_signal = self.avatar_url;
        self.page_owner.run(|| {
            spawn(async move {
                let outcome = cache
                    .load(
                        &url,
                        crate::image_cache::Placeholder::new(
                            crate::image_cache::ImageCategory::Character,
                        ),
                    )
                    .await;
                if avatar_url_signal.get_untracked().as_deref() != Some(url.as_str()) {
                    return;
                }
                if outcome.is_placeholder() {
                    avatar_src_signal.set(None);
                    avatar_path_signal.set(None);
                } else {
                    avatar_path_signal.set(
                        outcome
                            .cached_path()
                            .map(|path| path.to_string_lossy().into_owned()),
                    );
                    avatar_src_signal.set(Some(outcome.into_src()));
                }
            });
        });
    }

    /// Returns the cached account profile for the current target UID (tracked).
    pub(crate) fn cached_profile_value(&self) -> Option<AccountProfileCache> {
        self.cached_profile.get()
    }

    /// Returns the local overview metrics for the active UID (tracked).
    pub(crate) fn metrics_value(&self) -> UidOverviewMetrics {
        self.metrics.get()
    }

    /// Returns the current overview refresh notice (tracked).
    pub(crate) fn refresh_notice_value(&self) -> Option<Notice> {
        self.refresh_notice.get()
    }

    /// Returns the renderable local avatar path, when an avatar is cached.
    pub(crate) fn avatar_uri_value(&self) -> Option<String> {
        self.avatar_uri.get()
    }

    /// Returns whether a battle chronicle profile refresh is currently in flight.
    pub(crate) fn is_refreshing(&self) -> bool {
        self.refreshing.get()
    }

    /// Returns the reactive signal controlling the inline UID management drawer.
    pub(crate) fn uid_panel_open_signal(&self) -> Signal<bool> {
        self.uid_panel_open
    }

    /// Toggles visibility of the inline UID management drawer.
    pub(crate) fn toggle_uid_panel(&self) {
        self.uid_panel_open.update(|open| *open = !*open);
    }

    /// Builds the compact reactive state consumed by the sidebar account card.
    pub(crate) fn sidebar_state(
        &self,
        community_sign_in: &crate::community_sign_in::CommunitySignIn,
        game_sign_in: &crate::game_sign_in::GameSignIn,
    ) -> AccountSidebarState {
        let profile = self.profile;
        let cached = self.cached_profile;
        let avatar = self.avatar_src;
        let refreshing = self.refreshing;
        let tone_community = community_sign_in.clone();
        let tone_game = game_sign_in.clone();
        let title_community = community_sign_in.clone();
        let title_game = game_sign_in.clone();
        let sub_community = community_sign_in.clone();
        let sub_game = game_sign_in.clone();

        AccountSidebarState {
            title: Rc::new(move || {
                let state = profile.get();
                account_display_name(
                    &state,
                    cached.get().as_ref(),
                    refreshing.get(),
                    "未登录账号",
                )
            }),
            subtitle: Rc::new(move || {
                target_profile_uid(&profile.get())
                    .map_or_else(|| "点击添加账号".into(), |uid| format!("UID {uid}"))
            }),
            subtitle_tooltip: Rc::new(move || {
                target_profile_uid(&profile.get())
                    .map_or_else(|| "点击添加账号".into(), |uid| format!("UID {uid}"))
            }),
            avatar: Rc::new(move || avatar.get()),
            status_tone: Rc::new(move || {
                sidebar_auth_status(&profile.get(), &tone_community, &tone_game).0
            }),
            status_title: Rc::new(move || {
                sidebar_auth_status(&profile.get(), &title_community, &title_game)
                    .1
                    .into()
            }),
            status_subtitle: Rc::new(move || {
                sidebar_auth_status(&profile.get(), &sub_community, &sub_game)
                    .2
                    .into()
            }),
        }
    }

    /// Triggers an asynchronous battle chronicle refresh for the saved authorized account.
    pub(crate) fn refresh_profile(&self, manual: bool) {
        if self.refreshing.get_untracked() {
            return;
        }
        let Some((db, request)) = self.prepare_refresh_request(manual) else {
            return;
        };

        self.refreshing.set(true);
        if manual {
            self.refresh_notice
                .set(Some(Notice::info("正在同步米游社账号总览…")));
        }
        self.generation.update(|value| *value += 1);
        let current = self.generation.get_untracked();
        let this = self.clone();
        let miyoushe = Rc::clone(&self.miyoushe);

        self.page_owner.run(move || {
            spawn(async move {
                let missing_nickname = db
                    .load_account_profile_cache(&request.account.uid)
                    .ok()
                    .flatten()
                    .is_none_or(|cache| cache.nickname.is_none());
                let role_synced = if missing_nickname {
                    let synced = this.fallback_role_merge(&db).await;
                    if this.generation.get_untracked() != current {
                        return;
                    }
                    synced
                } else {
                    false
                };
                let outcome = miyoushe.fetch_account_profile(request).await;
                if this.generation.get_untracked() != current {
                    return;
                }
                this.apply_refresh_outcome(&db, outcome, role_synced, manual)
                    .await;
                this.refreshing.set(false);
            });
        });
    }

    fn prepare_refresh_request(&self, manual: bool) -> Option<(LocalDb, GameRecordRequest)> {
        let Some(account) = self.profile.get_untracked().account else {
            if manual {
                self.refresh_notice
                    .set(Some(Notice::warning("请先扫码添加米哈游账号后刷新资料")));
            }
            return None;
        };
        let Ok(db) = self.db.as_ref().cloned() else {
            if manual {
                self.refresh_notice
                    .set(Some(danger("本地数据库暂不可用，无法刷新资料")));
            }
            return None;
        };
        let device_grant = match db.grant(GrantScope::VerifiedWeb(&account)) {
            Ok(grant) => grant,
            Err(error) => {
                if manual {
                    self.refresh_notice.set(Some(danger(error)));
                }
                return None;
            }
        };
        let Some(auth) = device_grant.authorization else {
            if manual {
                self.refresh_notice
                    .set(Some(Notice::warning("米游社授权已失效，请重新扫码续期")));
            }
            return None;
        };
        let grant = CommunityGrant {
            web_cookie: auth.cookie_header,
            community_cookie: auth.community_cookie,
            device_id: device_grant.device_id,
        };
        Some((db, GameRecordRequest { account, grant }))
    }

    async fn apply_refresh_outcome(
        &self,
        db: &LocalDb,
        outcome: Result<AccountProfileCache, GameRecordFailure>,
        role_synced: bool,
        manual: bool,
    ) {
        match outcome {
            Ok(cache) => {
                if let Err(error) = db.save_account_profile_cache(&cache) {
                    if manual {
                        self.refresh_notice.set(Some(danger(error)));
                    }
                } else {
                    self.reload_from_db(&self.profile.get_untracked());
                    let cached_missing_nickname = cache.nickname.is_none()
                        && db
                            .load_account_profile_cache(&cache.uid)
                            .ok()
                            .flatten()
                            .is_none_or(|saved| saved.nickname.is_none());
                    if cached_missing_nickname && !role_synced {
                        self.fallback_role_merge(db).await;
                    }
                    if manual {
                        self.refresh_notice
                            .set(Some(Notice::success("已刷新米游社账号资料")));
                    } else {
                        self.refresh_notice.set(None);
                    }
                }
            }
            Err(failure) => {
                if !role_synced && !matches!(failure, GameRecordFailure::Authorization) {
                    self.fallback_role_merge(db).await;
                }
                if manual
                    || matches!(
                        failure,
                        GameRecordFailure::Private
                            | GameRecordFailure::Authorization
                            | GameRecordFailure::Verification
                    )
                {
                    let notice = match &failure {
                        GameRecordFailure::Other(message) => danger(message.clone()),
                        _ => Notice::warning(failure.player_message()),
                    };
                    self.refresh_notice.set(Some(notice));
                } else {
                    log::warn!("后台刷新米游社战绩失败：{}", failure.player_message());
                }
            }
        }
    }

    async fn fallback_role_merge(&self, db: &LocalDb) -> bool {
        let Some(account) = self.profile.get_untracked().account else {
            return false;
        };
        let Ok(grant) = db.grant(GrantScope::VerifiedWeb(&account)) else {
            return false;
        };
        let Some(auth) = grant.authorization else {
            return false;
        };
        if let Ok(role) = self.miyoushe.verify_role(auth, grant.device_id).await {
            let still_matches =
                self.profile
                    .get_untracked()
                    .account
                    .as_ref()
                    .is_some_and(|current| {
                        current.uid == account.uid && current.revision == account.revision
                    });
            if !still_matches {
                return false;
            }
            let cache = AccountProfileCache {
                uid: account.uid,
                nickname: role.nickname,
                region_name: role.region_name,
                avatar_url: None,
                adventure_rank: role.adventure_rank,
                active_days: None,
                achievement_number: None,
                avatar_number: None,
                full_fetter_avatar_num: None,
                spiral_abyss: None,
                role_combat_round: None,
                updated_at: 0,
            };
            if db.save_account_profile_cache(&cache).is_ok() {
                self.reload_from_db(&self.profile.get_untracked());
                return true;
            }
        }
        false
    }

    /// Renders the data source summary strip mounted inside the lightweight overview area.
    pub(crate) fn source_summary(&self) -> View {
        let profile = self.profile;
        let cached = self.cached_profile;
        let metrics = self.metrics;
        view()
            .test_id("account-source-summary")
            .tooltip(styled_tooltip(
                StyledTooltipProps::new(Placement::Top),
                "汇总米游社账号资料与本机保存的记录和背包快照。",
            ))
            .child(
                muted_text(move || {
                    let state = profile.get();
                    let snapshot_count = metrics.get().snapshot_count;
                    let has_chronicle = state.account.is_some()
                        || cached.get().is_some_and(|cache| cache.updated_at > 0);
                    let source = match (has_chronicle, state.active_uid.is_some()) {
                        (true, true) => "米游社资料 + 本地记录",
                        (true, false) => "米游社资料",
                        (false, true) => "本地记录",
                        (false, false) => "尚未选择游戏 UID",
                    };
                    format!("来源：{source} · 已存 {snapshot_count} 份快照")
                })
                .tabular_nums(),
            )
    }

    /// Renders the current account/UID summary card or the empty state.
    pub(crate) fn overview_section(
        &self,
        empty_add: Rc<dyn Fn() -> Option<AnyElement>>,
        auth_section: Rc<dyn Fn() -> AnyElement>,
    ) -> impl IntoElement + use<> {
        let this = self.clone();
        dynamic(move || {
            let state = this.profile.get();
            if state.active_uid.is_none() && state.account.is_none() {
                let open_spaces = this.clone();
                let mut actions = view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2();
                if let Some(add) = empty_add() {
                    actions = actions.child(add);
                }
                actions = actions.child(action_button("打开 UID 管理", move || {
                    open_spaces.uid_panel_open.set(true);
                }));
                return empty_state(
                    "尚未保存米哈游账号",
                    "扫码添加米哈游账号后，会自动创建绑定的游戏 UID 数据空间并同步资料；也可以打开 UID 管理先使用本地游戏数据空间。",
                    Some(actions),
                )
                .test_id("account-overview-empty")
                .into_element();
            }

            view()
                .test_id("account-overview-section")
                .w_full()
                .min_w(px(0.0))
                .gap_3()
                .child(this.summary_card(auth_section()))
                .child(crate::error_text::status_notice(this.refresh_notice))
                .into_element()
        })
    }

    fn summary_card(&self, auth: impl IntoElement) -> View {
        card_surface()
            .test_id("account-hero-card")
            .gap_3()
            .child(self.hero_content())
            .child(hairline())
            .child(self.stats_row())
            .child(hairline())
            .child(auth)
    }

    fn hero_content(&self) -> View {
        let profile = self.profile;
        let cached = self.cached_profile;
        let avatar = self.avatar_src;
        let refreshing = self.refreshing;
        let masked = self.uid_masked;

        view()
            .w_full()
            .min_w(px(0.0))
            .flex_row()
            .items_center()
            .gap_3()
            .child(circular_avatar(56.0, move || avatar.get(), "账号头像"))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap_1()
                    .child(
                        view()
                            .w_full()
                            .min_w(px(0.0))
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(card_heading(move || {
                                let state = profile.get();
                                account_display_name(
                                    &state,
                                    cached.get().as_ref(),
                                    refreshing.get(),
                                    "本地游戏空间",
                                )
                            }))
                            .child(dynamic(move || {
                                cached
                                    .get()
                                    .and_then(|cache| cache.region_name)
                                    .map(|region| tone_badge(region, Tone::Neutral))
                            })),
                    )
                    .child(muted_text(move || {
                        let state = profile.get();
                        match state.account.as_ref() {
                            Some(_) if is_bound_uid(&state) => "已关联米哈游账号".to_owned(),
                            Some(_) => "当前为本地游戏数据空间（未绑定当前米哈游账号）".into(),
                            None => "当前仅使用本地游戏数据空间".into(),
                        }
                    }))
                    .child(hero_uid_row(profile, masked)),
            )
    }

    fn stats_row(&self) -> View {
        let cached = self.cached_profile;
        let metrics = self.metrics;
        view()
            .test_id("account-stats-row")
            .w_full()
            .min_w(px(0.0))
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_3()
            .child(compact_stat(
                icons::COMPASS,
                "冒险等阶",
                move || {
                    cached
                        .get()
                        .and_then(|c| c.adventure_rank)
                        .map_or_else(|| "—".into(), |rank| rank.to_string())
                },
                "account-stat-adventure-rank",
            ))
            .child(compact_stat(
                icons::CALENDAR,
                "活跃天数",
                move || {
                    cached
                        .get()
                        .and_then(|c| c.active_days)
                        .map_or_else(|| "—".into(), format_grouped_u32)
                },
                "account-stat-active-days",
            ))
            .child(compact_stat(
                icons::TROPHY,
                "成就总数",
                move || {
                    let chronicle = cached.get().and_then(|c| c.achievement_number);
                    let local = metrics.get().local_achievement_count;
                    match chronicle {
                        Some(count) => format_grouped_u32(count),
                        None if local > 0 => format_grouped_usize(local),
                        None => "—".into(),
                    }
                },
                "account-stat-achievements",
            ))
            .child(compact_stat(
                icons::HEART,
                "好感满级角色",
                move || {
                    cached
                        .get()
                        .and_then(|c| c.full_fetter_avatar_num)
                        .map_or_else(|| "—".into(), |count| count.to_string())
                },
                "account-stat-friendship",
            ))
            .child(compact_stat(
                icons::LAYERS,
                "深境螺旋",
                move || {
                    cached
                        .get()
                        .and_then(|c| c.spiral_abyss)
                        .unwrap_or_else(|| "—".into())
                },
                "account-stat-abyss",
            ))
            .child(compact_stat(
                icons::STAR,
                "幻想真境剧诗",
                move || {
                    cached
                        .get()
                        .and_then(|c| c.role_combat_round)
                        .map_or_else(|| "—".into(), |round| format!("第 {round} 幕"))
                },
                "account-stat-theater",
            ))
    }

    /// Renders the lightweight data overview strip mounted below the sign-in cards.
    pub(crate) fn data_overview_section(&self, page: Signal<Page>) -> View {
        view()
            .test_id("account-data-overview")
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(card_heading("数据概览"))
                    .child(view().flex_1().min_w(px(0.0)))
                    .child(self.source_summary()),
            )
            .child(self.metric_items_row(page))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "renders the six compact data overview items at one shared layout site"
    )]
    fn metric_items_row(&self, page: Signal<Page>) -> View {
        let metrics = self.metrics;
        let cached = self.cached_profile;
        let mora = metric_item(
            "摩拉",
            move || {
                metrics
                    .get()
                    .mora
                    .map(u64::from)
                    .map_or_else(|| "—".into(), format_mora_value)
            },
            "account-metric-mora-value",
            move || {
                let m = metrics.get();
                format_mora_delta(m.mora_delta, m.snapshot_count)
            },
            "account-metric-mora-delta",
            "account-metric-mora-card",
            None,
        );
        let wishes = metric_item(
            "祈愿记录",
            move || format_grouped_usize(metrics.get().wish_count),
            "account-metric-wishes-value",
            move || {
                if metrics.get().wish_count > 0 {
                    "本地已保存 · 查看详情".into()
                } else {
                    "点击导入 UIGF 记录".into()
                }
            },
            "account-metric-wishes-delta",
            "account-metric-wishes-card",
            metric_action("查看祈愿记录", move || page.set(Page::Wishes)),
        );
        let characters = metric_item(
            "已拥有角色",
            move || {
                let local = metrics.get().local_character_count;
                let remote = cached
                    .get()
                    .and_then(|c| c.avatar_number)
                    .map(|count| count as usize);
                local
                    .filter(|&count| count > 0)
                    .or(remote)
                    .or(local)
                    .map_or_else(|| "—".into(), format_grouped_usize)
            },
            "account-metric-characters-value",
            move || {
                let local = metrics.get().local_character_count;
                let remote = cached.get().and_then(|c| c.avatar_number);
                if local.is_some_and(|count| count > 0) {
                    "点击查看已拥有角色".into()
                } else if remote.is_some() {
                    "来自米游社资料 · 查看详情".into()
                } else {
                    "前往已拥有角色".into()
                }
            },
            "account-metric-characters-delta",
            "account-metric-characters-card",
            metric_action("查看已拥有角色", move || page.set(Page::Profile)),
        );
        let weapons = metric_item(
            "武器",
            move || {
                metrics
                    .get()
                    .weapon_count
                    .map_or_else(|| "—".into(), format_grouped_usize)
            },
            "account-metric-weapons-value",
            move || {
                let m = metrics.get();
                format_count_delta(m.weapon_delta, m.snapshot_count, "导入背包快照后显示")
            },
            "account-metric-weapons-delta",
            "account-metric-weapons-card",
            metric_action("查看背包仓库", move || page.set(Page::Inventory)),
        );
        let artifacts = metric_item(
            "圣遗物",
            move || {
                metrics
                    .get()
                    .artifact_total
                    .map_or_else(|| "—".into(), format_grouped_usize)
            },
            "account-metric-artifacts-value",
            move || {
                let m = metrics.get();
                format_count_delta(m.artifact_delta, m.snapshot_count, "导入背包快照后显示")
            },
            "account-metric-artifacts-delta",
            "account-metric-artifacts-card",
            metric_action("查看背包仓库", move || page.set(Page::Inventory)),
        );
        let low_artifacts = metric_item(
            "4 星 / 3 星圣遗物",
            move || low_artifact_display(&metrics.get()),
            "account-metric-low-artifacts-value",
            move || {
                let m = metrics.get();
                format_pair_delta(
                    m.artifact_four_delta,
                    m.artifact_three_delta,
                    m.snapshot_count,
                )
            },
            "account-metric-low-artifacts-delta",
            "account-metric-low-artifacts-card",
            metric_action("查看圣遗物", move || page.set(Page::Inventory)),
        );
        view()
            .w_full()
            .min_w(px(0.0))
            .flex_row()
            .flex_wrap()
            .gap_3()
            .child(mora)
            .child(wishes)
            .child(characters)
            .child(weapons)
            .child(artifacts)
            .child(low_artifacts)
    }
}

fn hero_uid_row(profile: Signal<Profile>, masked: Signal<bool>) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            meta_text(move || {
                let uid = target_profile_uid(&profile.get()).unwrap_or_else(|| "—".into());
                let display = if uid == "—" || !masked.get() {
                    uid
                } else {
                    mask_uid(&uid)
                };
                format!("UID {display}")
            })
            .tabular_nums()
            .text_color(INK)
            .test_id("account-active-uid"),
        )
        .child(icon_button(
            "account-uid-mask-toggle",
            move || {
                if masked.get() {
                    "显示完整 UID"
                } else {
                    "隐藏完整 UID"
                }
            },
            move || AccessibilityState {
                pressed: Some(if masked.get() {
                    Checked::True
                } else {
                    Checked::False
                }),
                ..Default::default()
            },
            move || {
                if masked.get() {
                    icons::EYE_OFF
                } else {
                    icons::EYE
                }
            },
            move || masked.update(|flag| *flag = !*flag),
        ))
}

fn compact_stat(
    icon: &'static str,
    label: &'static str,
    value: impl Fn() -> String + 'static,
    value_test_id: &'static str,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(icon_svg(icon, IconSize::Small).text_color(MUTED_INK))
        .child(muted_text(label))
        .child(
            control_text(move || SharedString::from(value()))
                .tabular_nums()
                .text_color(INK)
                .test_id(value_test_id),
        )
}

type MetricAction = Option<(&'static str, Rc<dyn Fn()>)>;

#[cfg(target_os = "windows")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the non-Windows build shares this signature and returns no navigation action"
)]
fn metric_action(label: &'static str, action: impl Fn() + 'static) -> MetricAction {
    Some((label, Rc::new(action)))
}

#[cfg(not(target_os = "windows"))]
fn metric_action(_label: &'static str, _action: impl Fn() + 'static) -> MetricAction {
    None
}

fn metric_item(
    title: &'static str,
    value: impl Fn() -> String + 'static,
    value_test_id: &'static str,
    delta: impl Fn() -> String + 'static,
    delta_test_id: &'static str,
    card_test_id: &'static str,
    action: MetricAction,
) -> View {
    let content = view()
        .w_full()
        .min_w(px(0.0))
        .flex_col()
        .gap_1()
        .child(meta_text(title))
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_baseline()
                .gap_2()
                .child(
                    control_text(move || SharedString::from(value()))
                        .tabular_nums()
                        .text_color(INK)
                        .test_id(value_test_id),
                )
                .child(
                    meta_text(move || SharedString::from(delta()))
                        .tabular_nums()
                        .text_color(MUTED_INK)
                        .test_id(delta_test_id),
                ),
        );
    let base = view()
        .test_id(card_test_id)
        .flex_1()
        .min_w(px(168.0))
        .px(px(SPACE_2))
        .py(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .child(content);
    match action {
        Some((label, action)) => {
            let button = base
                .role(AccessibilityRole::Button)
                .label(label)
                .cursor_pointer()
                .transition()
                .duration(genshin_go_ui::motion::duration(
                    genshin_go_ui::motion::MICRO_MS,
                ))
                .hover(|style| style.bg(NAV_HOVER_BG))
                .active(|style| {
                    style
                        .bg(BUTTON_PRESS_BG)
                        .duration(genshin_go_ui::motion::duration(
                            genshin_go_ui::motion::PRESS_MS,
                        ))
                });
            register_button(button, action, None).0
        }
        None => base,
    }
}

pub(crate) fn low_artifact_display(metrics: &UidOverviewMetrics) -> String {
    match (metrics.artifact_four_star, metrics.artifact_three_star) {
        (Some(four), Some(three)) => {
            format!(
                "{} / {}",
                format_grouped_usize(four),
                format_grouped_usize(three)
            )
        }
        _ => "—".into(),
    }
}

pub(crate) fn target_profile_uid(state: &Profile) -> Option<String> {
    state
        .active_uid
        .clone()
        .or_else(|| state.account.as_ref().map(|account| account.uid.clone()))
}

pub(crate) fn is_bound_uid(state: &Profile) -> bool {
    state
        .account
        .as_ref()
        .is_some_and(|account| target_profile_uid(state).as_deref() == Some(account.uid.as_str()))
}

pub(crate) fn account_display_name(
    state: &Profile,
    cached: Option<&AccountProfileCache>,
    refreshing: bool,
    empty_fallback: &str,
) -> String {
    if let Some(nickname) = cached.and_then(|cache| cache.nickname.clone()) {
        return nickname;
    }
    if is_bound_uid(state) {
        if refreshing {
            "同步游戏昵称中…".into()
        } else {
            "旅行者".into()
        }
    } else if state.active_uid.is_some() {
        "本地游戏空间".into()
    } else {
        empty_fallback.to_owned()
    }
}

pub(crate) fn mask_uid(uid: &str) -> String {
    let chars: Vec<char> = uid.chars().collect();
    if chars.len() <= 4 {
        return uid.to_owned();
    }
    let head: String = chars[..2].iter().collect();
    let tail: String = chars[chars.len() - 2..].iter().collect();
    format!("{head}*****{tail}")
}

fn sidebar_auth_status(
    profile: &Profile,
    community_sign_in: &crate::community_sign_in::CommunitySignIn,
    game_sign_in: &crate::game_sign_in::GameSignIn,
) -> (StatusTone, &'static str, &'static str) {
    if profile.account.is_none() {
        return (StatusTone::Neutral, "未授权", "扫码开启自动签到");
    }
    if community_sign_in.needs_renewal().get() || game_sign_in.needs_renewal().get() {
        return (StatusTone::Danger, "授权失效", "打开账号页续期");
    }
    let community_signed = community_sign_in.signed();
    let game_visible = game_sign_in.visible();
    let game_signed = game_sign_in.signed();
    match (community_signed, game_visible, game_signed) {
        (true, false, _) | (true, true, true) => {
            (StatusTone::Positive, "已签到", "今日自动签到已完成")
        }
        (true, true, false) | (false, true, true) => {
            (StatusTone::Warning, "部分签到", "今日仍有签到待完成")
        }
        _ => (StatusTone::Accent, "已授权", "自动签到已就绪"),
    }
}

pub(crate) fn format_grouped_u32(value: u32) -> String {
    format_grouped_u64(u64::from(value))
}

pub(crate) fn format_grouped_usize(value: usize) -> String {
    format_grouped_u64(value as u64)
}

pub(crate) fn format_grouped_u64(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn format_wan_magnitude(abs_value: u64) -> String {
    if abs_value.is_multiple_of(10_000) {
        format!("{}万", abs_value / 10_000)
    } else {
        let tenths = (abs_value * 10 + 5_000) / 10_000;
        let whole = tenths / 10;
        let frac = tenths % 10;
        if frac == 0 {
            format!("{whole}万")
        } else {
            format!("{whole}.{frac}万")
        }
    }
}

pub(crate) fn format_mora_value(value: u64) -> String {
    if value >= 10_000 {
        format_wan_magnitude(value)
    } else {
        format_grouped_u64(value)
    }
}

pub(crate) fn format_mora_delta(delta: Option<i64>, snapshot_count: usize) -> String {
    match delta {
        Some(0) => "0 较上一份".into(),
        Some(value) if value > 0 => {
            let formatted = format_mora_value(value.unsigned_abs());
            format!("+{formatted} 较上一份")
        }
        Some(value) => {
            let formatted = format_mora_value(value.unsigned_abs());
            format!("-{formatted} 较上一份")
        }
        None if snapshot_count == 1 => "需 2 份快照对比".into(),
        None => "导入背包快照后显示".into(),
    }
}

pub(crate) fn format_count_delta(
    delta: Option<i64>,
    snapshot_count: usize,
    empty_hint: &str,
) -> String {
    match delta {
        Some(0) => "0 较上一份".into(),
        Some(value) if value > 0 => {
            format!("+{} 较上一份", format_grouped_u64(value.unsigned_abs()))
        }
        Some(value) => {
            format!("-{} 较上一份", format_grouped_u64(value.unsigned_abs()))
        }
        None if snapshot_count == 1 => "需 2 份快照对比".into(),
        None => empty_hint.into(),
    }
}

pub(crate) fn format_pair_delta(
    delta_four: Option<i64>,
    delta_three: Option<i64>,
    snapshot_count: usize,
) -> String {
    let signed = |value: i64| -> String {
        if value > 0 {
            format!("+{value}")
        } else {
            value.to_string()
        }
    };
    match (delta_four, delta_three) {
        (Some(four), Some(three)) => {
            format!("{} / {} 较上一份", signed(four), signed(three))
        }
        _ if snapshot_count == 1 => "需 2 份快照对比".into(),
        _ => "导入背包快照后显示".into(),
    }
}
