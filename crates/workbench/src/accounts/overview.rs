//! `MiYouShe` account overview state, battle chronicle cache, local metrics fusion, and sidebar summary.

use crate::error_text::{Notice, danger};
use crate::launcher::MiyoushePort;
use crate::local_db::{CommunityGrant, GrantScope, LocalDb};
use crate::profile::Profile;
use crate::role_data::RoleDataRevisions;
use genshin_go_core::miyoushe::game_record::{GameRecordFailure, GameRecordRequest};
use genshin_go_core::model::{AccountProfileCache, UidOverviewMetrics};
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
    avatar_uri: Signal<Option<String>>,
    avatar_url: Signal<Option<String>>,
    metrics: Signal<UidOverviewMetrics>,
    refreshing: Signal<bool>,
    refresh_notice: Signal<Option<Notice>>,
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
            avatar_uri: signal(None),
            avatar_url: signal(None),
            metrics: signal(UidOverviewMetrics::default()),
            refreshing: signal(false),
            refresh_notice: signal(None),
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
            if !state.uids.iter().any(|uid| uid == &account.uid) {
                auto_refresh.auto_refreshed_key.set(None);
                return;
            }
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
            self.avatar_uri.set(None);
            return;
        };
        let Some(cache) = self.image_cache.clone() else {
            return;
        };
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
                avatar_path_signal.set(if outcome.is_placeholder() {
                    None
                } else {
                    outcome
                        .cached_path()
                        .map(|path| path.to_string_lossy().into_owned())
                });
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
        let profile = self.profile.get_untracked();
        let Some(account) = profile.account else {
            if manual {
                self.refresh_notice
                    .set(Some(Notice::warning("请先扫码添加米哈游账号后刷新资料")));
            }
            return None;
        };
        if !profile.uids.iter().any(|uid| uid == &account.uid) {
            if manual {
                self.refresh_notice.set(Some(Notice::warning(format!(
                    "请先创建 UID {} 数据空间后刷新资料",
                    account.uid
                ))));
            }
            return None;
        }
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
                if !self
                    .profile
                    .get_untracked()
                    .uids
                    .iter()
                    .any(|uid| uid == &cache.uid)
                {
                    return;
                }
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
        let profile = self.profile.get_untracked();
        let Some(account) = profile.account else {
            return false;
        };
        if !profile.uids.iter().any(|uid| uid == &account.uid) {
            return false;
        }
        let Ok(grant) = db.grant(GrantScope::VerifiedWeb(&account)) else {
            return false;
        };
        let Some(auth) = grant.authorization else {
            return false;
        };
        if let Ok(role) = self.miyoushe.verify_role(auth, grant.device_id).await {
            let profile = self.profile.get_untracked();
            let still_matches = profile.account.as_ref().is_some_and(|current| {
                current.uid == account.uid && current.revision == account.revision
            }) && profile.uids.iter().any(|uid| uid == &account.uid);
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

/// Resolves the sidebar authorization status tone key and two status lines.
pub(crate) fn sidebar_auth_status(
    profile: &Profile,
    community_sign_in: &crate::community_sign_in::CommunitySignIn,
    game_sign_in: &crate::game_sign_in::GameSignIn,
) -> (&'static str, &'static str, &'static str) {
    if profile.account.is_none() {
        return ("neutral", "未授权", "扫码授权");
    }
    if community_sign_in.needs_renewal().get() || game_sign_in.needs_renewal().get() {
        return ("danger", "授权失效", "请重新扫码续期");
    }
    let community_signed = community_sign_in.signed();
    let game_visible = game_sign_in.visible();
    let game_signed = game_sign_in.signed();
    match (community_signed, game_visible, game_signed) {
        (true, false, _) | (true, true, true) => ("positive", "已签到", "今日自动签到已完成"),
        (true, true, false) | (false, true, true) => ("warning", "部分签到", "今日仍有签到待完成"),
        _ => ("accent", "已授权", "自动签到已就绪"),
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
        None if snapshot_count == 1 => "需 2 份快照".into(),
        None => "暂无快照".into(),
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
        None if snapshot_count == 1 => "需 2 份快照".into(),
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
        _ if snapshot_count == 1 => "需 2 份快照".into(),
        _ => "暂无快照".into(),
    }
}
