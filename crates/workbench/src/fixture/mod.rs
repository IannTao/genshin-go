use crate::accounts::{
    AccountOperation, AccountProfileCache, Authorization, GameRecordOperation, GameRecordRequest,
    QrSession, QrStatus, VerifiedRoleInfo,
};
use crate::community_sign_in::{Operation, Reward, SignInRequest, SignInResult};
use crate::daily_note_fixture_images::{AVATARS, SLOT_ICONS};
use crate::game_install::{
    DirectoryTaskControl, DirectoryTaskKind, DirectoryTaskOperation, DirectoryTaskReport,
    DirectoryTaskRequest, DirectoryTaskStage, ExpectedFile, Issue, IssueKind, PendingDirectoryTask,
    PendingPreload, PreloadReport, RepairReport, RollbackReport, ScanReport, UpdateReport,
    VerifyReport,
};
use crate::game_sign_in::{GameSignInRequest, GameSignInResult, Operation as GameSignInOperation};
use crate::launcher::{
    DesktopHost, DirectoryChoice, DirectoryPurpose, ElevatedRestartError, ElevationStatus,
    GameInstaller, GameLaunch, GameProcess, MiyoushePort, PlaytimeSample, StartupElevationBlock,
    WorkbenchRuntime,
};
use crate::settings::{Settings, backup_path};
use crate::sign_in::{Clock, Completion, Failure, FailureDetail};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use genshin_go_core::game_proxy::NoopGameProxyPort;
use genshin_go_core::local_db::{AppDataDir, LocalDb};
use genshin_go_core::miyoushe::daily_note::{
    DailyNoteFailure, DailyNoteOperation, DailyNoteRequest,
};
use genshin_go_core::model::{
    DailyNoteExpedition, DailyNoteLixing, DailyNoteProgress, DailyNoteSnapshot,
    DailyNoteTransformer,
};
use nsh_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, SystemTime},
};

pub mod profile;
mod profile_images;
pub use profile::{ProfileHost, ProfileHostEvent};

/// Selects the small default two-character profile fixture.
pub fn use_small_profile_fixture() {
    profile::configure(
        profile::ProfileSeedMode::Small,
        profile::ProfileImageMode::Loopback,
    );
}

/// Selects the contract fixture with Nahida overrides and equip fallbacks.
pub fn use_contract_profile_fixture() {
    profile::configure(
        profile::ProfileSeedMode::Contract,
        profile::ProfileImageMode::Loopback,
    );
}

/// Selects the 90-character, multi-snapshot large account fixture.
pub fn use_large_profile_fixture() {
    profile::configure(
        profile::ProfileSeedMode::Large,
        profile::ProfileImageMode::Loopback,
    );
}

/// Selects the small fixture with loopback images returning 404.
pub fn use_not_found_profile_fixture() {
    profile::configure(
        profile::ProfileSeedMode::Small,
        profile::ProfileImageMode::NotFound,
    );
}

/// Selects the small fixture with an unreachable image origin (offline).
pub fn use_offline_profile_fixture() {
    profile::configure(
        profile::ProfileSeedMode::Small,
        profile::ProfileImageMode::Offline,
    );
}

/// Clears any pending profile fixture configuration.
pub fn reset_profile_fixture_config() {
    profile::reset_configuration();
}

/// Returns the large-fixture card order metadata.
#[must_use]
pub fn profile_fixture_info() -> String {
    profile::fixture_info()
}

/// Returns the loopback image response log (`<status> <path>` per line).
#[must_use]
pub fn profile_image_request_log() -> String {
    profile_images::request_log()
}

/// Clears the loopback image response log.
pub fn reset_profile_image_requests() {
    profile_images::reset_requests();
}

/// Toggles the loopback fixture between 200 PNG responses and 404 failures.
pub fn set_profile_image_failure(failed: bool) {
    profile_images::set_failed(failed);
}

/// Returns how many loopback image responses returned 200.
#[must_use]
pub fn profile_image_served_count() -> u32 {
    profile_images::served_count()
}

/// Returns how many loopback image responses returned 404.
#[must_use]
pub fn profile_image_not_found_count() -> u32 {
    profile_images::not_found_count()
}

mod profile_metrics {
    use std::cell::Cell;

    #[derive(Clone, Copy, Default)]
    struct Counters {
        snapshots: u64,
        planner: u64,
        roster_cards: u64,
        details: u64,
        select_requests: u64,
        growth_plans: u64,
        growth_dashboard: u64,
    }

    thread_local! {
        static COUNTERS: Cell<Counters> = const {
            Cell::new(Counters {
                snapshots: 0,
                planner: 0,
                roster_cards: 0,
                details: 0,
                select_requests: 0,
                growth_plans: 0,
                growth_dashboard: 0,
            })
        };
        static LAST_SELECT_MS: Cell<u64> = const { Cell::new(0) };
    }

    fn update(change: impl FnOnce(&mut Counters)) {
        COUNTERS.with(|cell| {
            let mut counters = cell.get();
            change(&mut counters);
            cell.set(counters);
        });
    }

    pub(super) fn reset() {
        update(|counters| *counters = Counters::default());
        LAST_SELECT_MS.with(|cell| cell.set(0));
    }

    pub(super) fn snapshot() -> (u64, u64, u64, u64) {
        COUNTERS.with(|cell| {
            let counters = cell.get();
            (
                counters.snapshots,
                counters.planner,
                counters.roster_cards,
                counters.details,
            )
        })
    }

    pub(super) fn record_snapshot() {
        update(|counters| counters.snapshots += 1);
    }

    pub(super) fn record_planner() {
        update(|counters| counters.planner += 1);
    }

    pub(super) fn record_roster_card() {
        update(|counters| counters.roster_cards += 1);
    }

    pub(super) fn record_detail() {
        update(|counters| counters.details += 1);
    }

    pub(super) fn record_select_request() {
        update(|counters| counters.select_requests += 1);
    }

    pub(super) fn record_growth_plans() {
        update(|counters| counters.growth_plans += 1);
    }

    pub(super) fn record_growth_dashboard() {
        update(|counters| counters.growth_dashboard += 1);
    }

    pub(super) fn bridge_requests() -> (u64, u64, u64) {
        COUNTERS.with(|cell| {
            let counters = cell.get();
            (
                counters.select_requests,
                counters.growth_plans,
                counters.growth_dashboard,
            )
        })
    }

    pub(super) fn record_select_duration_ms(ms: u64) {
        LAST_SELECT_MS.with(|cell| cell.set(ms));
    }

    pub(super) fn last_select_ms() -> u64 {
        LAST_SELECT_MS.with(Cell::get)
    }
}

/// Resets the thread-local store and profile projection counters.
pub fn reset_profile_metrics() {
    genshin_go_core::test_metrics::reset();
    profile_metrics::reset();
}

/// Returns SQLite connections opened in the current measurement window.
#[must_use]
pub fn profile_store_connections() -> u32 {
    u32::try_from(genshin_go_core::test_metrics::snapshot().connections).unwrap_or(u32::MAX)
}

/// Returns roster/inventory JSON decodes in the current measurement window.
#[must_use]
pub fn profile_store_json_decodes() -> u32 {
    u32::try_from(genshin_go_core::test_metrics::snapshot().json_decodes).unwrap_or(u32::MAX)
}

/// Returns SQLite rows read in the current measurement window.
#[must_use]
pub fn profile_store_rows() -> u32 {
    u32::try_from(genshin_go_core::test_metrics::snapshot().rows).unwrap_or(u32::MAX)
}

/// Returns snapshot projections in the current measurement window.
#[must_use]
pub fn profile_snapshot_count() -> u32 {
    u32::try_from(profile_metrics::snapshot().0).unwrap_or(u32::MAX)
}

/// Returns planner recomputes in the current measurement window.
#[must_use]
pub fn profile_planner_recompute_count() -> u32 {
    u32::try_from(profile_metrics::snapshot().1).unwrap_or(u32::MAX)
}

/// Returns roster card projections in the current measurement window.
#[must_use]
pub fn profile_roster_card_count() -> u32 {
    u32::try_from(profile_metrics::snapshot().2).unwrap_or(u32::MAX)
}

/// Returns detail projections in the current measurement window.
#[must_use]
pub fn profile_detail_projection_count() -> u32 {
    u32::try_from(profile_metrics::snapshot().3).unwrap_or(u32::MAX)
}

/// Returns the last character-select bridge duration in milliseconds.
#[must_use]
pub fn profile_last_select_ms() -> u32 {
    u32::try_from(profile_metrics::last_select_ms()).unwrap_or(u32::MAX)
}

/// Returns the number of profile character-select requests in this window.
#[must_use]
pub fn profile_select_requests() -> u32 {
    u32::try_from(profile_metrics::bridge_requests().0).unwrap_or(u32::MAX)
}

/// Returns the number of growth plans requests in this window.
#[must_use]
pub fn profile_growth_plans_requests() -> u32 {
    u32::try_from(profile_metrics::bridge_requests().1).unwrap_or(u32::MAX)
}

/// Returns the number of growth dashboard requests in this window.
#[must_use]
pub fn profile_growth_dashboard_requests() -> u32 {
    u32::try_from(profile_metrics::bridge_requests().2).unwrap_or(u32::MAX)
}

/// Returns the optional screenshot output directory for real-window tests.
#[must_use]
pub fn profile_screenshot_dir() -> String {
    std::env::var("GENSHIN_GO_PROFILE_SCREENSHOT_DIR").unwrap_or_default()
}

mod wishes;

const CONFIRMED_WITH_NEW_COOKIE: u32 = 7;
const RENEWED_COOKIE: &str = "fixture-renewed-cookie";

static INVENTORY_BROWSE_CALLS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static ACHIEVEMENTS_BROWSE_CALLS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Counts inventory bridge browse calls for isolated fixture assertions.
pub fn inventory_browse_count() -> u32 {
    u32::try_from(INVENTORY_BROWSE_CALLS.load(std::sync::atomic::Ordering::Relaxed))
        .unwrap_or(u32::MAX)
}

/// Clears the fixture inventory browse counter.
pub fn reset_inventory_browse_count() {
    INVENTORY_BROWSE_CALLS.store(0, std::sync::atomic::Ordering::Relaxed);
}

/// Counts achievement bridge browse calls for isolated fixture assertions.
pub fn achievements_browse_count() -> u32 {
    u32::try_from(ACHIEVEMENTS_BROWSE_CALLS.load(std::sync::atomic::Ordering::Relaxed))
        .unwrap_or(u32::MAX)
}

/// Clears the fixture achievement browse counter.
pub fn reset_achievements_browse_count() {
    ACHIEVEMENTS_BROWSE_CALLS.store(0, std::sync::atomic::Ordering::Relaxed);
}

fn record_inventory_browse() {
    INVENTORY_BROWSE_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

fn record_achievements_browse() {
    ACHIEVEMENTS_BROWSE_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(target_os = "windows")]
mod capture;

enum DownloadOutcome {
    Interrupted,
    Complete,
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum PluginLaunchOutcome {
    Succeed,
    CancelElevation,
    SuspendFailed,
    PipelineFailed,
    Pending,
}

fn claimed(completion: Completion) -> SignInResult {
    SignInResult {
        completion,
        reward_claimed: true,
        reward: Some(Reward {
            name: "米游币".into(),
            count: 30,
        }),
    }
}

fn daily_note_fixture_image_entries() -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut entries = Vec::with_capacity(SLOT_ICONS.len() + AVATARS.len());
    for (url, encoded) in SLOT_ICONS {
        entries.push((
            url.to_owned(),
            STANDARD
                .decode(encoded)
                .map_err(|error| error.to_string())?,
        ));
    }
    for (index, encoded) in AVATARS.iter().enumerate() {
        entries.push((
            format!(
                "https://act-webstatic.mihoyo.com/hk4e/e20200928calculate/item_avatar_side_icon_u1536f/avatar-{}.png",
                index + 1
            ),
            STANDARD
                .decode(encoded)
                .map_err(|error| error.to_string())?,
        ));
    }
    Ok(entries)
}

/// Seeds the daily-note and avatar fixture icons into an isolated image cache
/// through `ImageCache`'s own persistence API (ADR-0005).
pub fn seed_daily_note_fixture_images(app_data: &AppDataDir) -> Result<(), String> {
    let entries = daily_note_fixture_image_entries()?;
    let refs = entries
        .iter()
        .map(|(url, bytes)| (url.as_str(), bytes.as_slice()))
        .collect::<Vec<_>>();
    crate::image_cache::ImageCache::seed_fixture_images(app_data, &refs)
}

fn fixture_expedition(
    index: usize,
    name: &str,
    finished: bool,
    remained_seconds: u64,
) -> DailyNoteExpedition {
    DailyNoteExpedition {
        avatar_side_icon: Some(format!(
            "https://act-webstatic.mihoyo.com/hk4e/e20200928calculate/item_avatar_side_icon_u1536f/avatar-{index}.png"
        )),
        name: Some(name.into()),
        finished,
        remained_seconds: Some(remained_seconds),
    }
}

fn fixture_daily_note_normal() -> DailyNoteSnapshot {
    DailyNoteSnapshot {
        uid: String::new(),
        current_resin: Some(18),
        max_resin: Some(200),
        resin_recovery_time: Some(87_360),
        finished_task_num: Some(4),
        total_task_num: Some(4),
        is_extra_task_reward_received: Some(true),
        remain_resin_discount_num: Some(3),
        resin_discount_num_limit: Some(3),
        current_expedition_num: Some(5),
        max_expedition_num: Some(5),
        expeditions: vec![
            fixture_expedition(1, "班尼特", false, 44_280),
            fixture_expedition(2, "菲谢尔", false, 44_280),
            fixture_expedition(3, "申鹤", false, 50_700),
            fixture_expedition(4, "夜兰", false, 50_700),
            fixture_expedition(5, "久岐忍", false, 60_000),
        ],
        current_home_coin: Some(780),
        max_home_coin: Some(2400),
        home_coin_recovery_time: Some(194_400),
        transformer: Some(DailyNoteTransformer {
            obtained: true,
            reached: false,
            remaining_seconds: 4 * 86_400 + 6 * 3_600,
        }),
        lixing: Some(DailyNoteLixing {
            period: Some(DailyNoteProgress {
                current: 8,
                total: 8,
            }),
            week: Some(DailyNoteProgress {
                current: 5,
                total: 5,
            }),
        }),
        fetched_at: 1_760_000_000,
    }
}

fn fixture_daily_note_alert() -> DailyNoteSnapshot {
    let mut snapshot = fixture_daily_note_normal();
    snapshot.current_resin = Some(194);
    snapshot.resin_recovery_time = Some(2_880);
    snapshot.expeditions[0].finished = true;
    snapshot.expeditions[1].finished = true;
    snapshot.expeditions[2].finished = true;
    snapshot.expeditions[0].remained_seconds = Some(0);
    snapshot.expeditions[1].remained_seconds = Some(0);
    snapshot.expeditions[2].remained_seconds = Some(0);
    snapshot.current_home_coin = Some(2400);
    snapshot.home_coin_recovery_time = Some(0);
    snapshot.finished_task_num = Some(3);
    snapshot.is_extra_task_reward_received = Some(false);
    snapshot.remain_resin_discount_num = Some(1);
    snapshot.transformer = Some(DailyNoteTransformer {
        obtained: true,
        reached: true,
        remaining_seconds: 0,
    });
    snapshot.lixing = Some(DailyNoteLixing {
        period: Some(DailyNoteProgress {
            current: 6,
            total: 8,
        }),
        week: Some(DailyNoteProgress {
            current: 3,
            total: 5,
        }),
    });
    snapshot
}

fn fixture_daily_note_lixing_missing() -> DailyNoteSnapshot {
    let mut snapshot = fixture_daily_note_normal();
    snapshot.lixing = None;
    snapshot
}

struct Environment {
    #[cfg(target_os = "windows")]
    capture: Rc<capture::Capture>,
    #[cfg(target_os = "windows")]
    game_running: Signal<bool>,
    #[cfg(target_os = "windows")]
    plugin_launches: Signal<u32>,
    #[cfg(target_os = "windows")]
    plugin_launch_mode: Signal<PluginLaunchOutcome>,
    #[cfg(target_os = "windows")]
    plugin_pending_outcome: Rc<Cell<Option<bool>>>,
    #[cfg(target_os = "windows")]
    injected_order: Signal<String>,
    launches: Signal<u32>,
    normal_launches: Signal<u32>,
    db: Result<LocalDb, String>,
    sign_in_day: Signal<u64>,
    suspended_seconds: Signal<u64>,
    playtime_running: Signal<bool>,
    playtime_active: Signal<u64>,
    playtime_wall: Signal<u64>,
    sign_in_reply: Signal<Result<SignInResult, Failure>>,
    sign_in_attempts: Signal<u32>,
    game_sign_in_reply: Signal<Result<GameSignInResult, Failure>>,
    game_sign_in_attempts: Signal<u32>,
    daily_note_reply: Signal<Result<DailyNoteSnapshot, DailyNoteFailure>>,
    daily_note_attempts: Signal<u32>,
    daily_note_delay_ms: Signal<u64>,
    uid_lookup: Signal<u32>,
    qr_status: Signal<u32>,
    slow_qr_creation: Signal<bool>,
    next_account: Signal<u32>,
    settings: Settings,
    settings_path: PathBuf,
    directories: RefCell<Vec<PathBuf>>,
    fail_launch: Signal<bool>,
    fail_open_directory: Signal<bool>,
    plugins_dir: PathBuf,
    _plugins_temp_guard: TempDirGuard,
    opened_directory: Signal<String>,
    plugin_fixture_status: Signal<String>,
    launched: Signal<String>,
    install_target: Rc<RefCell<Option<PathBuf>>>,
    install_progress: Rc<Cell<u64>>,
    install_outcome: Rc<Cell<Option<DownloadOutcome>>>,
    previous_install: RefCell<Option<DirectoryTaskControl>>,
    installed: Rc<RefCell<Option<PathBuf>>>,
    update_target: Rc<RefCell<Option<PathBuf>>>,
    update_outcome: Signal<u32>,
    verify_outcome: Signal<u32>,
    repair_outcome: Signal<u32>,
    repair_target: Rc<RefCell<Option<PathBuf>>>,
    repair_pending_files: Rc<Cell<usize>>,
    elevated_restarts: Signal<u32>,
    elevation_status: Signal<ElevationStatus>,
    admin_restart_outcome: Signal<u32>,
    login_start: Signal<bool>,
    discarded_updates: Signal<u32>,
    discarded_repairs: Signal<u32>,
    discarded_preloads: Signal<u32>,
    preload_released: Signal<bool>,
    preload_expired: Signal<bool>,
    preload_outcome: Signal<u32>,
    preload_stored: Rc<RefCell<Option<PendingPreload>>>,
    preload_downloaded: Rc<Cell<bool>>,
    preload_complete: Rc<Cell<bool>>,
    preload_progress: Rc<Cell<u64>>,
    previous_preload: RefCell<Option<DirectoryTaskControl>>,
    slow_tasks: Signal<bool>,
    wish_sync_mode: Signal<u32>,
    wish_sync_uid: Signal<String>,
}

impl MiyoushePort for Environment {
    fn sign_in_clock(&self) -> Option<Clock> {
        Some(Clock {
            day: self.sign_in_day.get_untracked(),
            suspended: Duration::from_secs(self.suspended_seconds.get_untracked()),
        })
    }

    fn community_sign_in(&self, request: SignInRequest) -> Operation {
        let day = request.day;
        let allow_submission = request.allow_submission;
        let current_day = self.sign_in_day.get_untracked();
        let result = self.sign_in_reply.get_untracked();
        self.sign_in_attempts.update(|count| *count += 1);
        Box::pin(async move {
            nsh_core::element::timer(Duration::from_secs(1)).await;
            assert_eq!(day, current_day);
            match result {
                Ok(result) if result.completion == Completion::Signed && !allow_submission => {
                    Err(Failure::Other("米游社尚未确认签到结果".into()))
                }
                result => result,
            }
        })
    }

    fn game_sign_in(&self, request: GameSignInRequest) -> GameSignInOperation {
        let account_id = request.account.account_id;
        let reply = self.game_sign_in_reply.get_untracked();
        self.game_sign_in_attempts.update(|count| *count += 1);
        Box::pin(async move {
            nsh_core::element::timer(Duration::from_millis(200)).await;
            reply.map(|mut result| {
                if account_id == "10002" {
                    result.reward_name = Some("摩拉".into());
                    result.reward_count = Some(5000);
                    result.month_signed_days = Some(3);
                }
                result
            })
        })
    }

    fn check_authorization(
        &self,
        authorization: Authorization,
        _device_id: String,
    ) -> AccountOperation<bool> {
        let valid = authorization.cookie_header == RENEWED_COOKIE;
        Box::pin(async move { Ok(valid) })
    }

    fn verify_uid(
        &self,
        authorization: Authorization,
        _device_id: String,
    ) -> AccountOperation<String> {
        let lookup = self.uid_lookup.get_untracked();
        Box::pin(async move {
            match lookup {
                1 => Err("未查到该米哈游账号的游戏 UID".into()),
                2 => Ok("987654321".into()),
                _ if authorization.account_id == "10002" => Ok("987654321".into()),
                _ => Ok("123456789".into()),
            }
        })
    }

    fn verify_role(
        &self,
        authorization: Authorization,
        device_id: String,
    ) -> AccountOperation<VerifiedRoleInfo> {
        let operation = self.verify_uid(authorization, device_id);
        Box::pin(async move {
            operation.await.map(|uid| VerifiedRoleInfo {
                uid,
                nickname: Some("望月旅人".into()),
                region_name: Some("天空岛".into()),
                adventure_rank: Some(60),
            })
        })
    }

    fn poll_qr(&self, _qr: QrSession) -> AccountOperation<QrStatus> {
        let status = self.qr_status.get_untracked();
        let account = self.next_account.get_untracked();
        let qr_status = self.qr_status;
        Box::pin(async move {
            let result = match status {
                1 => Ok(QrStatus::Scanned),
                2 | CONFIRMED_WITH_NEW_COOKIE => Ok(QrStatus::Confirmed(Authorization {
                    account_id: format!("1000{account}"),
                    cookie_header: if status == CONFIRMED_WITH_NEW_COOKIE {
                        RENEWED_COOKIE
                    } else {
                        "fixture-original-cookie"
                    }
                    .into(),
                    community_cookie: None,
                })),
                3 => Ok(QrStatus::Expired),
                4 => Ok(QrStatus::Cancelled),
                5 => Err("网络失败：无法连接米哈游服务，请重试".into()),
                6 => Err("扫码服务拒绝请求：设备或网络环境存在风险（-3503）".into()),
                _ => Ok(QrStatus::Waiting),
            };
            // Fixture scenarios set once before the scan modal opens: a scanned
            // code advances to confirmation on the next poll, an expired code
            // recovers to a confirmable code after refresh, and transient
            // failures reset to a waiting code for a refreshed QR.
            match status {
                1 | 3 => qr_status.set(2),
                4 | 5 | 6 => qr_status.set(0),
                _ => {}
            }
            result
        })
    }

    fn create_qr(&self, _device_id: String) -> AccountOperation<QrSession> {
        let slow = self.slow_qr_creation.get_untracked();
        Box::pin(async move {
            if slow {
                nsh_core::element::timer(std::time::Duration::from_secs(1)).await;
            }
            Ok(QrSession {
                url: "https://user.mihoyo.com/fixture".into(),
                ticket: "fixture".into(),
                device: "fixture".into(),
            })
        })
    }

    fn fetch_daily_note(&self, request: DailyNoteRequest) -> DailyNoteOperation {
        let uid = request.account.uid;
        let reply = self.daily_note_reply.get_untracked();
        let delay_ms = self.daily_note_delay_ms.get_untracked();
        self.daily_note_attempts.update(|count| *count += 1);
        Box::pin(async move {
            if delay_ms > 0 {
                nsh_core::element::timer(Duration::from_millis(delay_ms)).await;
            }
            reply.map(|mut snapshot| {
                snapshot.uid = uid;
                snapshot.fetched_at =
                    genshin_go_core::miyoushe::unix_seconds().unwrap_or(snapshot.fetched_at);
                snapshot
            })
        })
    }

    fn fetch_account_profile(&self, request: GameRecordRequest) -> GameRecordOperation {
        Box::pin(async move {
            Ok(AccountProfileCache {
                uid: request.account.uid,
                nickname: Some("望月旅人".into()),
                region_name: Some("天空岛".into()),
                avatar_url: None,
                adventure_rank: Some(60),
                active_days: Some(820),
                achievement_number: Some(1280),
                avatar_number: Some(68),
                full_fetter_avatar_num: Some(26),
                spiral_abyss: Some("12-3".into()),
                role_combat_round: Some(10),
                updated_at: 1_700_000_000,
            })
        })
    }
}

impl DesktopHost for Environment {
    fn discover(&self) -> Result<Vec<PathBuf>, String> {
        Ok(self
            .directories
            .borrow()
            .iter()
            .filter(|p| p.as_path() != Path::new("E:/手动目录"))
            .cloned()
            .collect())
    }

    fn validate(&self, path: &Path) -> Result<PathBuf, String> {
        if self.directories.borrow().contains(&path.to_path_buf())
            || self.installed.borrow().as_deref() == Some(path)
        {
            Ok(path.into())
        } else {
            Err("不是国服官服游戏目录".into())
        }
    }

    fn pick_directory(&self, purpose: DirectoryPurpose) -> DirectoryChoice {
        let path = match purpose {
            DirectoryPurpose::GameInstallation => "E:/手动目录",
            DirectoryPurpose::InstallParent => "F:/新安装位置",
        };
        Box::pin(async move { Ok(Some(path.into())) })
    }

    fn launch_game(&self, directory: &Path, plugins: &[PathBuf]) -> GameLaunch {
        if plugins.is_empty() {
            self.launches.update(|n| *n += 1);
            self.normal_launches.update(|n| *n += 1);
            if self.fail_launch.get_untracked() {
                return GameLaunch::Ready(Err("系统拒绝启动".into()));
            }
            self.launched
                .set(format!("请求启动：{}", directory.display()));
            #[cfg(target_os = "windows")]
            {
                let running = self.game_running;
                running.set(true);
                return GameLaunch::Ready(Ok(Some(
                    Box::new(move || running.get_untracked()) as GameProcess
                )));
            }
            #[cfg(not(target_os = "windows"))]
            return GameLaunch::Ready(Ok(None));
        }
        #[cfg(target_os = "windows")]
        {
            self.plugin_launches.update(|n| *n += 1);
            let order = plugins
                .iter()
                .map(|path| {
                    path.strip_prefix(&self.plugins_dir)
                        .unwrap_or(path)
                        .to_string_lossy()
                        .replace('\\', "/")
                })
                .collect::<Vec<_>>()
                .join(" -> ");
            self.injected_order.set(order);

            let mode = self.plugin_launch_mode.get_untracked();
            let pending = self.plugin_pending_outcome.clone();
            let directory = directory.to_path_buf();
            let launches = self.launches;
            let launched = self.launched;
            let running = self.game_running;
            return GameLaunch::Pending(Box::pin(async move {
                let outcome = match mode {
                    PluginLaunchOutcome::Succeed => Ok(()),
                    PluginLaunchOutcome::CancelElevation => Err("已取消管理员权限请求".to_owned()),
                    PluginLaunchOutcome::SuspendFailed => Err("挂起创建游戏进程失败".to_owned()),
                    PluginLaunchOutcome::PipelineFailed => Err("插件注入握手通道失败".to_owned()),
                    PluginLaunchOutcome::Pending => {
                        while pending.get().is_none() {
                            nsh_core::element::timer(Duration::from_millis(40)).await;
                        }
                        if pending.get() == Some(true) {
                            Ok(())
                        } else {
                            Err("已取消管理员权限请求".to_owned())
                        }
                    }
                };
                outcome?;
                launches.update(|n| *n += 1);
                launched.set(format!("请求启动：{}", directory.display()));
                running.set(true);
                Ok(Some(
                    Box::new(move || running.get_untracked()) as GameProcess
                ))
            }));
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = plugins;
            GameLaunch::Ready(Err("本期仅支持 Windows 插件注入".into()))
        }
    }

    fn open_directory(&self, directory: &Path) -> Result<(), String> {
        if self.fail_open_directory.get_untracked() {
            return Err("模拟打开插件目录失败".into());
        }
        let is_plugins = directory
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("plugins"));
        self.opened_directory.set(if is_plugins {
            format!("已请求打开插件目录：{}", directory.display())
        } else {
            format!("已请求打开游戏目录：{}", directory.display())
        });
        Ok(())
    }

    fn client_version(&self, directory: &Path) -> Option<String> {
        let path = directory.to_string_lossy().replace('\\', "/");
        let version = if path.contains("GenshinImpactInstallationWithALongFolderName") {
            "6.0.0"
        } else if path.starts_with("D:/") {
            "5.2.0"
        } else if path.starts_with("C:/") {
            "5.2.0"
        } else if path.starts_with("F:/") {
            "6.1.0"
        } else {
            "5.2.0"
        };
        Some(version.to_owned())
    }

    fn available_space(&self, _directory: &Path) -> Option<u64> {
        Some(137_438_953_472)
    }

    #[cfg(target_os = "windows")]
    fn start_capture(&self) -> crate::launcher::CaptureLaunch {
        self.capture.launch()
    }

    fn playtime_sample(&self) -> Result<PlaytimeSample, String> {
        Ok(PlaytimeSample {
            running: self.playtime_running.get_untracked(),
            wall_clock: SystemTime::UNIX_EPOCH
                + Duration::from_secs(self.playtime_wall.get_untracked()),
            active: Duration::from_secs(self.playtime_active.get_untracked()),
        })
    }

    fn installer(&self) -> Option<&dyn GameInstaller> {
        Some(self)
    }

    fn elevation_status(&self) -> ElevationStatus {
        self.elevation_status.get_untracked()
    }

    fn restart_elevated(&self) -> Result<(), ElevatedRestartError> {
        self.elevated_restarts.update(|count| *count += 1);
        match self.admin_restart_outcome.get_untracked() {
            0 => Ok(()),
            1 => Err(ElevatedRestartError::Cancelled),
            2 => Err(ElevatedRestartError::Failed(
                "系统拒绝启动管理员实例".into(),
            )),
            _ => Err(ElevatedRestartError::Unsupported),
        }
    }

    fn startup_elevation_block(&self) -> Option<StartupElevationBlock> {
        self.login_start
            .get_untracked()
            .then_some(StartupElevationBlock::LaunchedAtLogin)
    }
}

impl GameInstaller for Environment {
    fn pending(&self, kind: DirectoryTaskKind) -> Result<Option<PendingDirectoryTask>, String> {
        Ok(match kind {
            DirectoryTaskKind::Install => self
                .install_target
                .borrow()
                .clone()
                .map(PendingDirectoryTask::Install),
            DirectoryTaskKind::Update => self
                .update_target
                .borrow()
                .clone()
                .map(PendingDirectoryTask::Update),
            DirectoryTaskKind::Repair => self
                .repair_target
                .borrow()
                .clone()
                .map(PendingDirectoryTask::Repair),
            DirectoryTaskKind::Preload => self
                .preload_stored
                .borrow()
                .clone()
                .map(PendingDirectoryTask::Preload),
        })
    }

    fn run(
        &self,
        request: DirectoryTaskRequest,
        control: DirectoryTaskControl,
    ) -> DirectoryTaskOperation {
        match request {
            DirectoryTaskRequest::Install { parent } => {
                if self
                    .previous_install
                    .borrow()
                    .as_ref()
                    .is_some_and(|previous| !previous.is_paused())
                {
                    return Box::pin(async { Err("上次下载仍在运行".into()) });
                }
                if parent.is_some() == self.install_target.borrow().is_some() {
                    return Box::pin(async {
                        Err("下载目标与保存的任务不一致".into())
                    });
                }
                self.previous_install.replace(Some(control.clone()));
                if let Some(parent) = parent {
                    self.install_target
                        .replace(Some(parent.join("Genshin Impact Game")));
                    self.install_progress.set(1);
                }
                let progress = self.install_progress.clone();
                let outcome = self.install_outcome.clone();
                let pending = self.install_target.clone();
                let installed = self.installed.clone();
                let settings = self.settings.clone();
                Box::pin(async move {
                    while !control.is_paused() {
                        control.report(progress.get(), 100);
                        match outcome.take() {
                            Some(DownloadOutcome::Interrupted) => {
                                return Err("下载连接断开".into());
                            }
                            Some(DownloadOutcome::Complete) => {
                                let path = pending.take();
                                settings
                                    .set_default_directory(path.as_deref())
                                    .map_err(|error| format!("保存默认目录失败：{error}"))?;
                                installed.replace(path.clone());
                                return Ok(DirectoryTaskReport::Install(path));
                            }
                            None => {
                                nsh_core::element::timer(Duration::from_millis(200)).await;
                            }
                        }
                    }
                    Ok(DirectoryTaskReport::Install(None))
                })
            }
            DirectoryTaskRequest::Update { directory } => {
                let outcome = self.update_outcome.get_untracked();
                let pending = self.update_target.clone();
                let installed = self.installed.clone();
                Box::pin(async move {
                    control.set_stage(DirectoryTaskStage::Checking);
                    control.report(40, 100);
                    nsh_core::element::timer(Duration::from_millis(200)).await;
                    if outcome == 2 {
                        pending.replace(Some(directory.clone()));
                        return Ok(DirectoryTaskReport::Update(UpdateReport::NeedsElevation {
                            directory,
                        }));
                    }
                    if outcome == 1 {
                        pending.replace(None);
                        return Ok(DirectoryTaskReport::Update(UpdateReport::Failed {
                            error: "写入 data.bin 失败".into(),
                            rollback: RollbackReport::RolledBack,
                        }));
                    }
                    control.set_stage(DirectoryTaskStage::Downloading);
                    control.report(100, 100);
                    pending.replace(None);
                    installed.replace(Some(directory));
                    Ok(DirectoryTaskReport::Update(UpdateReport::Applied {
                        target: "7.3.0".into(),
                    }))
                })
            }
            DirectoryTaskRequest::Verify { .. } => {
                let outcome = self.verify_outcome.get_untracked();
                let slow = self.slow_tasks.get_untracked();
                Box::pin(async move {
                    control.set_stage(DirectoryTaskStage::Scanning);
                    control.report_scan(1, 4);
                    nsh_core::element::timer(Duration::from_millis(if slow { 2500 } else { 600 }))
                        .await;
                    if control.is_cancelled() {
                        return Ok(DirectoryTaskReport::Verify(VerifyReport::Cancelled));
                    }
                    if control.is_paused() {
                        return Ok(DirectoryTaskReport::Verify(VerifyReport::Paused));
                    }
                    Ok(DirectoryTaskReport::Verify(VerifyReport::Scanned(
                        if outcome == 1 {
                            verify_issues_report()
                        } else if outcome == 2 {
                            verify_all_issues_report()
                        } else {
                            verify_clean_report()
                        },
                    )))
                })
            }
            DirectoryTaskRequest::Repair { directory, files } => {
                let outcome = self.repair_outcome.get_untracked();
                let pending = self.repair_target.clone();
                let pending_files = self.repair_pending_files.clone();
                let slow = self.slow_tasks.get_untracked();
                Box::pin(async move {
                    control.set_stage(DirectoryTaskStage::Applying);
                    nsh_core::element::timer(Duration::from_millis(if slow { 2500 } else { 600 }))
                        .await;
                    if control.is_cancelled() {
                        return Ok(DirectoryTaskReport::Repair(RepairReport::Cancelled));
                    }
                    if control.is_paused() {
                        return Ok(DirectoryTaskReport::Repair(RepairReport::Paused));
                    }
                    if outcome == 3 {
                        return Err(
                            "拒绝访问：当前用户没有该目录或文件的写入权限（Windows 错误 5）。如果游戏安装在 Program Files 等受保护目录，请以管理员身份重启启动器后重试"
                                .into(),
                        );
                    }
                    if outcome == 2 {
                        pending.replace(Some(directory.clone()));
                        pending_files.set(files.len());
                        return Ok(DirectoryTaskReport::Repair(RepairReport::NeedsElevation {
                            directory,
                            target: "7.2.0".into(),
                        }));
                    }
                    if outcome == 1 {
                        return Ok(DirectoryTaskReport::Repair(RepairReport::Failed {
                            error: "写入 data.bin 失败".into(),
                            rollback: RollbackReport::RolledBack,
                        }));
                    }
                    pending.replace(None);
                    let repaired = if files.is_empty() {
                        pending_files.replace(0)
                    } else {
                        pending_files.set(0);
                        files.len()
                    };
                    Ok(DirectoryTaskReport::Repair(RepairReport::Repaired {
                        target: "7.2.0".into(),
                        repaired,
                        recheck: verify_clean_report(),
                    }))
                })
            }
            DirectoryTaskRequest::PreloadCheck { .. } => {
                let released = self.preload_released.get_untracked();
                let expired = self.preload_expired.get_untracked();
                let downloaded = self.preload_downloaded.get();
                Box::pin(async move {
                    nsh_core::element::timer(Duration::from_millis(200)).await;
                    if expired {
                        return Ok(DirectoryTaskReport::Preload(PreloadReport::Expired {
                            target: "7.3.0".into(),
                            released: "7.4.0".into(),
                        }));
                    }
                    let staged_bytes = if downloaded { 100 } else { 0 };
                    if released {
                        Ok(DirectoryTaskReport::Preload(PreloadReport::Released {
                            current: "7.2.0".into(),
                            target: "7.3.0".into(),
                            download_bytes: 100,
                            staged_bytes,
                        }))
                    } else {
                        Ok(DirectoryTaskReport::Preload(PreloadReport::Available {
                            current: "7.2.0".into(),
                            released: "7.2.0".into(),
                            target: "7.3.0".into(),
                            download_bytes: 100,
                            staged_bytes,
                        }))
                    }
                })
            }
            DirectoryTaskRequest::PreloadDownload { directory } => {
                if self
                    .previous_preload
                    .borrow()
                    .as_ref()
                    .is_some_and(|previous| !previous.is_paused())
                {
                    return Box::pin(async { Err("上次预下载仍在运行".into()) });
                }
                let outcome = self.preload_outcome.get_untracked();
                self.previous_preload.replace(Some(control.clone()));
                if outcome == 1 {
                    self.preload_stored.replace(Some(PendingPreload {
                        directory: directory.clone(),
                        current: String::new(),
                        target: String::new(),
                        downloaded: false,
                        download_bytes: 0,
                    }));
                    return Box::pin(async move {
                        Ok(DirectoryTaskReport::Preload(
                            PreloadReport::NeedsElevation { directory },
                        ))
                    });
                }
                self.preload_stored.replace(Some(PendingPreload {
                    directory,
                    current: "7.2.0".into(),
                    target: "7.3.0".into(),
                    downloaded: false,
                    download_bytes: 100,
                }));
                let progress = self.preload_progress.clone();
                let complete = self.preload_complete.clone();
                let released = self.preload_released;
                let downloaded = self.preload_downloaded.clone();
                let stored = self.preload_stored.clone();
                Box::pin(async move {
                    loop {
                        if control.is_paused() {
                            return Ok(DirectoryTaskReport::Preload(PreloadReport::Paused));
                        }
                        control.set_stage(DirectoryTaskStage::Downloading);
                        if complete.get() {
                            downloaded.set(true);
                            if let Some(saved) = stored.borrow_mut().as_mut() {
                                saved.downloaded = true;
                            }
                            control.report(100, 100);
                            return Ok(DirectoryTaskReport::Preload(if released.get_untracked() {
                                PreloadReport::ReadyToInstall {
                                    current: "7.2.0".into(),
                                    target: "7.3.0".into(),
                                    download_bytes: 100,
                                }
                            } else {
                                PreloadReport::Downloaded {
                                    current: "7.2.0".into(),
                                    target: "7.3.0".into(),
                                    download_bytes: 100,
                                }
                            }));
                        }
                        progress.set((progress.get() + 20).min(80));
                        control.report(progress.get(), 100);
                        nsh_core::element::timer(Duration::from_millis(200)).await;
                    }
                })
            }
            DirectoryTaskRequest::PreloadInstall { directory } => {
                let expired = self.preload_expired.get_untracked();
                let outcome = self.preload_outcome.get_untracked();
                let downloaded = self.preload_downloaded.clone();
                let stored = self.preload_stored.clone();
                let installed = self.installed.clone();
                let settings = self.settings.clone();
                Box::pin(async move {
                    nsh_core::element::timer(Duration::from_millis(200)).await;
                    if expired {
                        return Ok(DirectoryTaskReport::Preload(PreloadReport::Expired {
                            target: "7.3.0".into(),
                            released: "7.4.0".into(),
                        }));
                    }
                    if outcome == 1 {
                        return Ok(DirectoryTaskReport::Preload(
                            PreloadReport::NeedsElevation { directory },
                        ));
                    }
                    downloaded.set(false);
                    *stored.borrow_mut() = None;
                    settings
                        .set_default_directory(Some(&directory))
                        .map_err(|error| format!("保存默认目录失败：{error}"))?;
                    installed.replace(Some(directory));
                    Ok(DirectoryTaskReport::Preload(PreloadReport::Applied {
                        target: "7.3.0".into(),
                    }))
                })
            }
            DirectoryTaskRequest::PreloadClear { .. } => {
                let downloaded = self.preload_downloaded.clone();
                let stored = self.preload_stored.clone();
                Box::pin(async move {
                    downloaded.set(false);
                    *stored.borrow_mut() = None;
                    Ok(DirectoryTaskReport::Cleared)
                })
            }
        }
    }

    fn discard_pending(&self, kind: DirectoryTaskKind) -> Result<(), String> {
        match kind {
            DirectoryTaskKind::Install => Err("当前环境不支持取消安装任务".into()),
            DirectoryTaskKind::Update => {
                self.discarded_updates.update(|count| *count += 1);
                self.update_target.replace(None);
                Ok(())
            }
            DirectoryTaskKind::Repair => {
                self.discarded_repairs.update(|count| *count += 1);
                self.repair_target.replace(None);
                self.repair_pending_files.set(0);
                Ok(())
            }
            DirectoryTaskKind::Preload => {
                self.discarded_preloads.update(|count| *count += 1);
                self.preload_stored.replace(None);
                self.preload_downloaded.set(false);
                Ok(())
            }
        }
    }
}

fn verify_expected(path: &str) -> ExpectedFile {
    ExpectedFile {
        category: "game".into(),
        path: path.into(),
        size: 10,
        md5: "0".repeat(32),
    }
}

fn verify_clean_report() -> ScanReport {
    ScanReport {
        target: "7.2.0".into(),
        total: 4,
        issues: Vec::new(),
    }
}

fn verify_issues_report() -> ScanReport {
    ScanReport {
        target: "7.2.0".into(),
        total: 4,
        issues: vec![
            Issue {
                file: verify_expected("missing.bin"),
                kind: IssueKind::Missing,
            },
            Issue {
                file: verify_expected("data.bin"),
                kind: IssueKind::HashMismatch {
                    expected: "0".repeat(32),
                    actual: "1".repeat(32),
                },
            },
        ],
    }
}

fn verify_all_issues_report() -> ScanReport {
    ScanReport {
        target: "7.2.0".into(),
        total: 5,
        issues: vec![
            Issue {
                file: verify_expected("missing.bin"),
                kind: IssueKind::Missing,
            },
            Issue {
                file: verify_expected("sized.bin"),
                kind: IssueKind::SizeMismatch {
                    expected: 10,
                    actual: 4,
                },
            },
            Issue {
                file: verify_expected("data.bin"),
                kind: IssueKind::HashMismatch {
                    expected: "0".repeat(32),
                    actual: "1".repeat(32),
                },
            },
        ],
    }
}

fn fixture_runtime(
    app_data: AppDataDir,
    db: Result<LocalDb, String>,
    environment: Rc<Environment>,
    settings: Settings,
) -> WorkbenchRuntime {
    let wish_sync: Rc<dyn crate::wishes::port::WishSyncPort> =
        Rc::new(wishes::FixtureWishSync::new(Rc::clone(&environment)));
    WorkbenchRuntime {
        app_data: Ok(app_data),
        local_db: db,
        miyoushe: environment.clone(),
        desktop: Some(environment),
        game_proxy: Rc::new(NoopGameProxyPort),
        settings,
        wish_sync: Some(wish_sync),
        image_cache_origin: None,
        bridge_observers: bridge_observers(),
    }
}

fn bridge_observers() -> crate::bridge_observers::BridgeObservers {
    crate::bridge_observers::BridgeObservers::default()
        .with_inventory_browse(Rc::new(record_inventory_browse))
        .with_achievements_browse(Rc::new(record_achievements_browse))
        .with_profile_snapshot(Rc::new(profile_metrics::record_snapshot))
        .with_profile_planner(Rc::new(profile_metrics::record_planner))
        .with_profile_roster_card(Rc::new(profile_metrics::record_roster_card))
        .with_profile_detail(Rc::new(profile_metrics::record_detail))
        .with_profile_select_request(Rc::new(profile_metrics::record_select_request))
        .with_profile_select_duration(Rc::new(profile_metrics::record_select_duration_ms))
        .with_growth_plans_request(Rc::new(profile_metrics::record_growth_plans))
        .with_growth_dashboard_request(Rc::new(profile_metrics::record_growth_dashboard))
}

/// Events emitted by the isolated fixture host.
#[derive(Debug, Clone, PartialEq, Event)]
pub enum FixtureHostEvent {
    /// The fixture runtime and bridges are installed for a session generation.
    #[args(generation)]
    Ready(u32),
}

/// The isolated application environment for launcher interaction tests.
#[component]
pub fn FixtureHost(cx: Scope<FixtureHostEvent>) -> impl IntoElement {
    static FIXTURE_TEMP_COUNTER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    let seq = FIXTURE_TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let plugins_root_parent = std::env::temp_dir().join(format!(
        "genshin-go-fixture-plugins-{}-{}-{seq}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let Ok(app_data) = AppDataDir::new(plugins_root_parent.clone()) else {
        return view().child(text("无法初始化测试数据目录"));
    };
    let db = LocalDb::open(app_data.clone());
    let _ = seed_daily_note_fixture_images(&app_data);
    let seed_db = db.clone();
    let plugins_dir = app_data.plugins_root();
    let database_file = app_data.database_path();
    let settings_path = app_data.settings_path();
    let settings = Settings::open(&settings_path);
    #[cfg(target_os = "windows")]
    let capture = Rc::new(capture::Capture::new());
    let environment = Rc::new(Environment {
        #[cfg(target_os = "windows")]
        capture: capture.clone(),
        #[cfg(target_os = "windows")]
        game_running: signal(false),
        #[cfg(target_os = "windows")]
        plugin_launches: signal(0),
        #[cfg(target_os = "windows")]
        plugin_launch_mode: signal(PluginLaunchOutcome::Succeed),
        #[cfg(target_os = "windows")]
        plugin_pending_outcome: Rc::default(),
        #[cfg(target_os = "windows")]
        injected_order: signal(String::new()),
        launches: signal(0),
        normal_launches: signal(0),
        db: db.clone(),
        sign_in_day: signal(1),
        suspended_seconds: signal(0),
        playtime_running: signal(false),
        playtime_active: signal(0),
        playtime_wall: signal(1_800_000_000),
        sign_in_reply: signal(Ok(claimed(Completion::AlreadySigned))),
        sign_in_attempts: signal(0),
        game_sign_in_reply: signal(Ok(GameSignInResult {
            completion: Completion::AlreadySigned,
            reward_name: Some("原石".into()),
            reward_count: Some(20),
            month_signed_days: Some(12),
        })),
        game_sign_in_attempts: signal(0),
        daily_note_reply: signal(Ok(fixture_daily_note_normal())),
        daily_note_attempts: signal(0),
        daily_note_delay_ms: signal(0),
        uid_lookup: signal(0),
        qr_status: signal(0),
        slow_qr_creation: signal(false),
        next_account: signal(1),
        settings: settings.clone(),
        settings_path: settings_path.clone(),
        directories: RefCell::new(vec![
            "C:/原神".into(),
            "D:/原神".into(),
            "E:/手动目录".into(),
        ]),
        fail_launch: signal(false),
        fail_open_directory: signal(false),
        plugins_dir,
        _plugins_temp_guard: TempDirGuard(plugins_root_parent.clone()),
        opened_directory: signal(String::new()),
        plugin_fixture_status: signal(String::new()),
        launched: signal(String::new()),
        install_target: Rc::default(),
        install_progress: Rc::default(),
        install_outcome: Rc::default(),
        previous_install: RefCell::new(None),
        installed: Rc::default(),
        update_target: Rc::default(),
        update_outcome: signal(0),
        verify_outcome: signal(0),
        repair_outcome: signal(0),
        repair_target: Rc::default(),
        repair_pending_files: Rc::default(),
        elevated_restarts: signal(0),
        elevation_status: signal(ElevationStatus::Standard),
        admin_restart_outcome: signal(0),
        login_start: signal(false),
        discarded_updates: signal(0),
        discarded_repairs: signal(0),
        discarded_preloads: signal(0),
        preload_released: signal(false),
        preload_expired: signal(false),
        preload_outcome: signal(0),
        preload_stored: Rc::default(),
        preload_downloaded: Rc::default(),
        preload_complete: Rc::default(),
        preload_progress: Rc::default(),
        previous_preload: RefCell::new(None),
        slow_tasks: signal(false),
        wish_sync_mode: signal(wishes::SUCCESS),
        wish_sync_uid: signal("123450888".to_owned()),
    });
    let runtime_owner = Rc::new(RefCell::new(None::<Owner>));
    {
        let (owner, ()) = nsh_core::element::create_root(|| {
            crate::launcher::install_bridge_runtime(fixture_runtime(
                app_data.clone(),
                db.clone(),
                environment.clone(),
                settings.clone(),
            ));
        });
        *runtime_owner.borrow_mut() = Some(owner);
    }
    effect(move || cx.emit(FixtureHostEvent::Ready(1)));
    let remove_environment = environment.clone();
    let undiscoverable_environment = environment.clone();
    let single_environment = environment.clone();
    let move_environment = environment.clone();
    let other_launcher = environment.clone();
    let plugins_dir_populate = environment.plugins_dir.clone();
    let plugins_dir_alpha = environment.plugins_dir.clone();
    let plugins_dir_beta = environment.plugins_dir.clone();
    let plugins_dir_verify = environment.plugins_dir.clone();
    let database_file_verify = database_file;
    let unknown_inventory_status = signal(String::new());
    let wish_seed_status = signal(String::new());
    let wish_seed_db = seed_db.clone();
    let qr_status = environment.qr_status;
    let uid_lookup = environment.uid_lookup;
    let slow_qr_creation = environment.slow_qr_creation;
    let next_account = environment.next_account;
    let fail_settings = environment.settings_path.clone();
    let fail_launch = environment.fail_launch;
    let fail_open_directory = environment.fail_open_directory;
    let opened_directory = environment.opened_directory;
    let plugin_fixture_status = environment.plugin_fixture_status;
    let status_populate = plugin_fixture_status;
    let status_alpha = plugin_fixture_status;
    let status_verify = plugin_fixture_status;
    let status_config = plugin_fixture_status;
    let launched = environment.launched;
    let total_launches = environment.launches;
    let normal_launches = environment.normal_launches;
    let plugin_launch_controls = signal(false);
    let wish_sync_mode = environment.wish_sync_mode;
    #[cfg(target_os = "windows")]
    let plugin_launches = environment.plugin_launches;
    #[cfg(target_os = "windows")]
    let plugin_launch_mode = environment.plugin_launch_mode;
    #[cfg(target_os = "windows")]
    let plugin_pending_outcome = environment.plugin_pending_outcome.clone();
    #[cfg(target_os = "windows")]
    let injected_order = environment.injected_order;
    let generation = signal(0_u32);
    let reopen_app_data = app_data;
    let reopen_db = db;
    let reopen_environment = environment.clone();
    let reopen_settings = settings;
    let reopen_owner = Rc::clone(&runtime_owner);
    effect(move || {
        if generation.get() == 0 {
            return;
        }
        if let Some(previous) = reopen_owner.borrow_mut().take() {
            previous.dispose();
        }
        let (owner, ()) = nsh_core::element::create_root(|| {
            crate::launcher::install_bridge_runtime(fixture_runtime(
                reopen_app_data.clone(),
                reopen_db.clone(),
                reopen_environment.clone(),
                reopen_settings.clone(),
            ));
        });
        *reopen_owner.borrow_mut() = Some(owner);
        cx.emit(FixtureHostEvent::Ready(generation.get_untracked() + 1));
    });
    #[cfg(target_os = "windows")]
    let capture_controls = {
        let capture = capture.clone();
        let game_running = environment.game_running;
        let visible = signal(false);
        Some(
            view()
                .flex_row()
                .gap_2()
                .child(
                    view()
                        .on_press(move || visible.update(|flag| *flag = !*flag))
                        .child(text("内置抓包模")),
                )
                .child(when(
                    move || visible.get(),
                    move || capture::controls(capture.clone(), game_running),
                )),
        )
    };
    #[cfg(not(target_os = "windows"))]
    let capture_controls = None::<View>;
    let sign_in_day = environment.sign_in_day;
    let suspended_seconds = environment.suspended_seconds;
    let playtime_running = environment.playtime_running;
    let playtime_active = environment.playtime_active;
    let playtime_wall = environment.playtime_wall;
    let playtime_controls = signal(false);
    let sign_in_reply = environment.sign_in_reply;
    let sign_in_attempts = environment.sign_in_attempts;
    let game_sign_in_reply = environment.game_sign_in_reply;
    let game_sign_in_attempts = environment.game_sign_in_attempts;
    let game_sign_in_controls = signal(false);
    let daily_note_reply = environment.daily_note_reply;
    let daily_note_attempts = environment.daily_note_attempts;
    let daily_note_delay_ms = environment.daily_note_delay_ms;
    let daily_note_controls = signal(false);
    let install_progress = environment.install_progress.clone();
    let interrupted_install = environment.install_outcome.clone();
    let completed_install = environment.install_outcome.clone();
    let verify_issues = environment.verify_outcome;
    let verify_clean = environment.verify_outcome;
    let repair_succeeds = environment.repair_outcome;
    let repair_fails = environment.repair_outcome;
    let repair_denied = environment.repair_outcome;
    let repair_needs_elevation = environment.repair_outcome;
    let update_succeeds = environment.update_outcome;
    let update_fails = environment.update_outcome;
    let update_needs_elevation = environment.update_outcome;
    let preload_succeeds = environment.preload_outcome;
    let preload_needs_elevation = environment.preload_outcome;
    let admin_elevation_status = environment.elevation_status;
    let admin_restart_outcome = environment.admin_restart_outcome;
    let admin_restarts = environment.elevated_restarts;
    let fixture_login_start = environment.login_start;
    let preload_available = environment.preload_released;
    let preload_released = environment.preload_released;
    let preload_expired = environment.preload_expired;
    let preload_complete = environment.preload_complete.clone();
    let slow_tasks = environment.slow_tasks;
    // NSH 0.12 headless text is taller; wrap the fixture controls so the panel
    // stays compact and leaves the AppShell under test a usable height even at
    // narrow viewports.
    view()
        .w_full()
        .flex_row()
        .flex_wrap()
        .flex_shrink(0.0)
        .child(capture_controls)
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(
                    view()
                        .on_press(move || sign_in_day.update(|day| *day += 1))
                        .child(text("模拟签到跨日")),
                )
                .child(
                    view()
                        .on_press(move || suspended_seconds.update(|seconds| *seconds += 10))
                        .child(text("模拟休眠恢复")),
                )
                .child(
                    view()
                        .test_id("fixture-playtime-controls")
                        .on_press(move || playtime_controls.update(|open| *open = !*open))
                        .child(text("模拟游玩")),
                )
                // Share the existing row so the fixture panel keeps its height at narrow
                // window sizes and does not clip the AppShell under test.
                .child(
                    view()
                        .test_id("fixture-daily-note-controls")
                        .on_press(move || daily_note_controls.update(|open| *open = !*open))
                        .child(text(move || {
                            format!("模拟便签 {}", daily_note_attempts.get())
                        })),
                ),
        )
        .child(when(move || playtime_controls.get(), move || {
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    view()
                        .test_id("fixture-playtime-start")
                        .on_press(move || playtime_running.set(true))
                        .child(text("模拟游玩开始")),
                )
                .child(
                    view()
                        .test_id("fixture-playtime-advance")
                        .on_press(move || {
                            playtime_active.update(|seconds| *seconds += 60);
                            playtime_wall.update(|seconds| *seconds += 60);
                        })
                        .child(text("模拟游玩 60 秒")),
                )
                .child(
                    view()
                        .test_id("fixture-playtime-stop")
                        .on_press(move || playtime_running.set(false))
                        .child(text("模拟游玩退出")),
                )
        }))
        .child(
            view()
                .on_press(move || sign_in_reply.set(Err(Failure::Other("无法连接米游社".into()))))
                .child(text("模拟签到网络失败")),
        )
        .child(
            view()
                .on_press(move || sign_in_reply.set(Ok(claimed(Completion::Signed))))
                .child(text("模拟当天签到尚未完成")),
        )
        .child(
            view()
                .on_press(move || {
                    sign_in_reply.set(Ok(SignInResult {
                        completion: Completion::AlreadySigned,
                        reward_claimed: false,
                        reward: None,
                    }))
                })
                .child(text("模拟签到已完成但奖励未确认")),
        )
        .child(
            view()
                .on_press(move || sign_in_reply.set(Ok(claimed(Completion::AlreadySigned))))
                .child(text("模拟签到状态已确认领取")),
        )
        .child(
            view()
                .on_press(move || {
                    sign_in_reply.set(Ok(SignInResult {
                        completion: Completion::AlreadySigned,
                        reward_claimed: true,
                        reward: None,
                    }));
                })
                .child(text("模拟签到奖励数量缺失")),
        )
        .child(
            view()
                .on_press(move || sign_in_reply.set(Err(Failure::Timeout)))
                .child(text("模拟签到超时")),
        )
        .child(
            view()
                .on_press(move || {
                    sign_in_reply.set(Err(Failure::Verification(FailureDetail {
                        retcode: Some(5003),
                        message: "请完成安全验证".into(),
                        occurred_at: Some(1_798_703_788),
                    })));
                })
                .child(text("模拟签到需要人工验证")),
        )
        .child(
            view()
                .on_press(move || {
                    sign_in_reply.set(Err(Failure::Authorization(FailureDetail {
                        retcode: Some(-100),
                        message: "请先登录".into(),
                        occurred_at: Some(1_798_703_788),
                    })));
                })
                .child(text("模拟签到授权失效")),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(text(move || {
                    format!("签到请求次数：{}", sign_in_attempts.get())
                }))
                .child(
                    view()
                        .test_id("fixture-game-sign-in-controls")
                        .on_press(move || game_sign_in_controls.update(|open| *open = !*open))
                        .child(text(move || {
                            format!("游戏签到请求次数：{}", game_sign_in_attempts.get())
                        })),
                ),
        )
        .child(when(move || game_sign_in_controls.get(), move || {
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    view()
                        .on_press(move || {
                            game_sign_in_reply.set(Ok(GameSignInResult {
                                completion: Completion::AlreadySigned,
                                reward_name: Some("原石".into()),
                                reward_count: Some(20),
                                month_signed_days: Some(12),
                            }));
                        })
                        .child(text("模拟游戏签到已签到")),
                )
                .child(
                    view()
                        .on_press(move || {
                            game_sign_in_reply.set(Err(Failure::Other("无法连接米游社".into())));
                        })
                        .child(text("模拟游戏签到网络失败")),
                )
                .child(
                    view()
                        .on_press(move || game_sign_in_reply.set(Err(Failure::Timeout)))
                        .child(text("模拟游戏签到超时")),
                )
                .child(
                    view()
                        .on_press(move || {
                            game_sign_in_reply.set(Err(Failure::verification()));
                        })
                        .child(text("模拟游戏签到需要安全验证")),
                )
                .child(
                    view()
                        .on_press(move || {
                            game_sign_in_reply.set(Err(Failure::authorization()));
                        })
                        .child(text("模拟游戏签到授权失效")),
                )
        }))
        .child(when(move || daily_note_controls.get(), move || {
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    view()
                        .test_id("fixture-daily-note-normal")
                        .on_press(move || {
                            daily_note_reply.set(Ok(fixture_daily_note_normal()));
                        })
                        .child(text("便签正常")),
                )
                .child(
                    view()
                        .test_id("fixture-daily-note-alert")
                        .on_press(move || {
                            daily_note_reply.set(Ok(fixture_daily_note_alert()));
                        })
                        .child(text("便签高饱和")),
                )
                .child(
                    view()
                        .test_id("fixture-daily-note-lixing-missing")
                        .on_press(move || {
                            daily_note_reply.set(Ok(fixture_daily_note_lixing_missing()));
                        })
                        .child(text("便签缺失砺行修远")),
                )
                .child(
                    view()
                        .test_id("fixture-daily-note-auth")
                        .on_press(move || {
                            daily_note_reply.set(Err(DailyNoteFailure::Authorization));
                        })
                        .child(text("便签授权失效")),
                )
                .child(
                    view()
                        .test_id("fixture-daily-note-risk")
                        .on_press(move || {
                            daily_note_reply.set(Err(DailyNoteFailure::Verification));
                        })
                        .child(text("便签风控校验")),
                )
                .child(
                    view()
                        .test_id("fixture-daily-note-timeout")
                        .on_press(move || {
                            daily_note_reply.set(Err(DailyNoteFailure::Timeout));
                        })
                        .child(text("便签超时")),
                )
                .child(
                    view()
                        .test_id("fixture-daily-note-slow")
                        .on_press(move || {
                            daily_note_delay_ms.set(900);
                        })
                        .child(text("便签刷新慢")),
                )
                .child(
                    view()
                        .test_id("fixture-daily-note-fast")
                        .on_press(move || {
                            daily_note_delay_ms.set(0);
                        })
                        .child(text("便签刷新快")),
                )
        }))
        .child(
            view()
                .on_press(move || uid_lookup.set(1))
                .child(text("模拟查不到游戏 UID")),
        )
        .child(
            view()
                .on_press(move || uid_lookup.set(0))
                .child(text("模拟查到唯一游戏 UID")),
        )
        .child(
            view()
                .on_press(move || uid_lookup.set(2))
                .child(text("模拟归属 UID 改变")),
        )
        .child(
            view()
                .on_press(move || slow_qr_creation.set(true))
                .child(text("模拟延迟创建二维码")),
        )
        .child(
            view()
                .on_press(move || qr_status.set(2))
                .child(text("模拟扫码确认")),
        )
        .child(
            view()
                .on_press(move || qr_status.set(CONFIRMED_WITH_NEW_COOKIE))
                .child(text("模拟扫码确认新凭据")),
        )
        .child(
            view()
                .on_press(move || qr_status.set(1))
                .child(text("模拟已扫描")),
        )
        .child(
            view()
                .on_press(move || qr_status.set(3))
                .child(text("模拟二维码过期")),
        )
        .child(
            view()
                .on_press(move || qr_status.set(4))
                .child(text("模拟手机取消")),
        )
        .child(
            view()
                .on_press(move || qr_status.set(5))
                .child(text("模拟扫码网络失败")),
        )
        .child(
            view()
                .on_press(move || qr_status.set(6))
                .child(text("模拟服务风控")),
        )
        .child(
            view()
                .on_press(move || next_account.set(2))
                .child(text("模拟另一米哈游账号")),
        )
        .child(
            view()
                .on_press(move || {
                    let saved = other_launcher
                        .db
                        .as_ref()
                        .map_err(Clone::clone)
                        .and_then(|db| {
                            db.save_authorization(
                                Authorization {
                                    account_id: "10002".into(),
                                    cookie_header: "fixture-cookie".into(),
                                    community_cookie: None,
                                },
                                "987654321",
                                None,
                            )
                        });
                    assert!(saved.is_ok(), "{}", saved.err().unwrap_or_default());
                })
                .child(text("模拟另一启动器先保存授权")),
        )
        .child(
            view()
                .on_press(move || generation.update(|g| *g += 1))
                .child(text("重新打开启动器")),
        )
        .child(view().w_full().flex_row().flex_wrap().gap_2()
        .child(
            view()
                .w_full()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    view()
                        .on_press(move || remove_environment.directories.borrow_mut().clear())
                        .child(text("模拟安装已移除")),
                )
                .child(
                    view()
                        .on_press(move || install_progress.set(40))
                        .child(text("模拟下载进度更新")),
                )
                .child(
                    view()
                        .on_press(move || {
                            interrupted_install.set(Some(DownloadOutcome::Interrupted))
                        })
                        .child(text("模拟下载网络中断")),
                )
                .child(
                    view()
                        .on_press(move || completed_install.set(Some(DownloadOutcome::Complete)))
                        .child(text("模拟下载完成")),
                )
                .child(
                    view()
                        .on_press(move || verify_issues.set(1))
                        .child(text("模拟校验发现问题")),
                )
                .child(
                    view()
                        .on_press(move || verify_issues.set(2))
                        .child(text("模拟校验三类问题")),
                )
                .child(
                    view()
                        .on_press(move || verify_clean.set(0))
                        .child(text("模拟校验无问题")),
                )
                .child(
                    view()
                        .on_press(move || {
                            repair_succeeds.set(0);
                            update_succeeds.set(0);
                            preload_succeeds.set(0);
                        })
                        .child(text("模拟修复成功")),
                )
                .child(
                    view()
                        .on_press(move || {
                            repair_fails.set(1);
                            update_fails.set(1);
                        })
                        .child(text("模拟修复失败回退")),
                )
                .child(
                    view()
                        .on_press(move || repair_denied.set(3))
                        .child(text("模拟修复拒绝访问")),
                )
                .child(
                    view()
                        .on_press(move || {
                            repair_needs_elevation.set(2);
                            update_needs_elevation.set(2);
                            preload_needs_elevation.set(1);
                        })
                        .child(text("模拟修复需要管理员权限")),
                )
                .child(
                    view()
                        .on_press({
                            let released = preload_available;
                            let expired = preload_expired;
                            move || {
                                released.set(false);
                                expired.set(false);
                            }
                        })
                        .child(text("模拟预下载可用")),
                )
                .child(
                    view()
                        .on_press({
                            let complete = preload_complete.clone();
                            move || complete.set(true)
                        })
                        .child(text("模拟预下载完成")),
                )
                .child(
                    view()
                        .on_press(move || preload_released.set(true))
                        .child(text("模拟预下载已发布")),
                )
                .child(
                    view()
                        .on_press(move || preload_expired.set(true))
                        .child(text("模拟预下载过期")),
                )
                .child(
                    view()
                        .on_press(move || slow_tasks.update(|flag| *flag = !*flag))
                        .child(text("模拟慢速任务")),
                ),
        )
        .child(
            view()
                .on_press(move || {
                    undiscoverable_environment.directories.replace(vec!["E:/手动目录".into()]);
                })
                .child(text("模拟未自动发现安装")),
        )
        .child(
            view()
                .on_press(move || {
                    single_environment.directories.replace(vec![
                        r"D:\Games\原神中文目录\GenshinImpactInstallationWithALongFolderName\Genshin Impact Game".into(),
                    ]);
                })
                .child(text("模拟仅发现一处安装")),
        )
        .child(
            view()
                .on_press(move || {
                    move_environment.directories.replace(vec!["F:/已移动/原神".into()]);
                })
                .child(text("模拟移动安装")),
        )
        .child(
            view()
                .on_press(move || {
                    let backup = backup_path(&fail_settings);
                    let _ = std::fs::remove_file(&backup);
                    let _ = std::fs::create_dir(&backup);
                })
                .child(text("模拟配置写入失败")),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    view()
                        .on_press(move || admin_elevation_status.set(ElevationStatus::Standard))
                        .child(text("模拟普通权限")),
                )
                .child(
                    view()
                        .on_press(move || admin_elevation_status.set(ElevationStatus::Elevated))
                        .child(text("模拟已是管理员")),
                )
                .child(
                    view()
                        .on_press(move || admin_restart_outcome.set(0))
                        .child(text("模拟管理员启动成功")),
                )
                .child(
                    view()
                        .on_press(move || admin_restart_outcome.set(1))
                        .child(text("模拟取消管理员启动")),
                )
                .child(
                    view()
                        .on_press(move || admin_restart_outcome.set(2))
                        .child(text("模拟管理员启动失败")),
                )
                .child(
                    view()
                        .on_press(move || fixture_login_start.set(true))
                        .child(text("模拟开机自启启动")),
                )
                .child(
                    view()
                        .on_press(move || fixture_login_start.set(false))
                        .child(text("模拟手动启动")),
                )
                .child(text(move || {
                    format!("管理员重启次数：{}", admin_restarts.get())
                })),
        )
        .child(
            view()
                .on_press(move || fail_launch.set(true))
                .child(text("模拟系统启动失败")),
        )
        .child(
            view()
                .on_press(move || {
                    let result = populate_fixture_plugins(&plugins_dir_populate);
                    status_populate.set(result.err().unwrap_or_else(|| "已放入测试插件".into()));
                })
                .child(text("放插件")),
        )
        .child(
            view()
                .on_press({
                    let plugins_dir_alpha = plugins_dir_alpha.clone();
                    move || {
                        let result = write_alpha_tool(&plugins_dir_alpha);
                        status_alpha
                            .set(result.err().unwrap_or_else(|| "已重新放入AlphaTool".into()));
                    }
                })
                .child(text("补Alpha")),
        )
        .child(
            view()
                .on_press(move || plugin_launch_controls.set(true))
                .child(text("注模")),
        )
        .child(
            view()
                .on_press(move || {
                    let plugins_dir_ok = plugins_dir_verify.is_dir();
                    let zed_ok =
                        std::fs::read(plugins_dir_verify.join("ZedPlugin").join("Entry.DLL"))
                            .is_ok_and(|bytes| bytes == b"entry-bytes");
                    let alpha_exists = plugins_dir_verify.join("AlphaTool").exists();
                    let db_exists = database_file_verify.is_file();
                    status_verify.set(format!(
                        "磁盘校验：plugins_dir={plugins_dir_ok} zed_dll={zed_ok} alpha_exists={alpha_exists} db_exists={db_exists}"
                    ));
                })
                .child(text("验插件盘")),
        )
        .child(
            view()
                .on_press(move || {
                    status_config.set(
                        verify_alpha_config(&plugins_dir_alpha)
                            .unwrap_or_else(|error| format!("插件配置读取失败：{error}")),
                    );
                })
                .child(text("验配置")),
        )
        .child(
            view()
                .on_press(move || fail_open_directory.update(|flag| *flag = !*flag))
                .child(text("切开目错")),
        )
        .child({
            #[cfg(target_os = "windows")]
            {
                let seed_db = seed_db.clone();
                Some(
                    view()
                        .test_id("fixture-seed-inventory")
                        .on_press(move || {
                            let result = seed_db
                                .as_ref()
                                .map_err(Clone::clone)
                                .and_then(|seed_db| {
                                    seed_db
                                        .load_profile()
                                        .and_then(|profile| {
                                            profile.active_uid.ok_or_else(|| {
                                                "请先创建 UID 数据空间".to_owned()
                                            })
                                        })
                                        .and_then(|uid| {
                                            seed_db.seed_weapon_snapshot_for_tests(
                                                &uid,
                                                "2026-12-04T00:00:00Z",
                                                1_764_806_400_000_000_000,
                                                r#"[{"key":"UnknownBlade","level":1,"ascension":0,"refinement":1,"location":"","lock":false}]"#,
                                            )?;
                                            seed_db.seed_material_snapshot_for_tests(
                                                &uid,
                                                "2026-12-05T00:00:00Z",
                                                1_764_892_800_000_000_000,
                                                &[("Mora", 500), ("UnknownMaterial", 1)],
                                            )
                                        })
                                });
                            unknown_inventory_status
                                .set(result.err().unwrap_or_else(|| "已写入背包历史样本".into()));
                        })
                        .child(text("模拟背包历史样本")),
                )
            }
            #[cfg(not(target_os = "windows"))]
            {
                None::<View>
            }
        })
        .child(when(
            move || !unknown_inventory_status.get().is_empty(),
            move || text(move || unknown_inventory_status.get()),
        ))
        )
        .child(
            view()
                .test_id("fixture-seed-wishes")
                .on_press(move || {
                    let result = wish_seed_db
                        .as_ref()
                        .map_err(Clone::clone)
                        .and_then(|db| {
                            let uid = db
                                .load_profile()?
                                .active_uid
                                .ok_or_else(|| "请先创建 UID 数据空间".to_owned())?;
                            db.seed_wish_history_for_tests(&uid, include_str!("../../../../tests/.fixture/wishes.json"))
                        });
                    wish_seed_status.set(result.err().unwrap_or_else(|| "已写入祈愿样本".into()));
                })
                .child(text("模拟祈愿记录")),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    view()
                        .on_press(move || wish_sync_mode.set(wishes::SUCCESS))
                        .child(text("模拟祈愿同步成功")),
                )
                .child(
                    view()
                        .on_press(move || wish_sync_mode.set(wishes::NO_DIRECTORY))
                        .child(text("模拟祈愿同步未找到目录")),
                )
                .child(
                    view()
                        .on_press(move || wish_sync_mode.set(wishes::NOT_OPENED))
                        .child(text("模拟祈愿同步未打开历史")),
                )
                .child(
                    view()
                        .on_press(move || wish_sync_mode.set(wishes::EXPIRED))
                        .child(text("模拟祈愿同步链接过期")),
                )
                .child(
                    view()
                        .on_press(move || wish_sync_mode.set(wishes::RATE_LIMITED))
                        .child(text("模拟祈愿同步请求频繁")),
                )
                .child(
                    view()
                        .on_press(move || wish_sync_mode.set(wishes::NETWORK))
                        .child(text("模拟祈愿同步网络异常")),
                )
                .child(
                    view()
                        .on_press(move || wish_sync_mode.set(wishes::UID_MISMATCH))
                        .child(text("模拟祈愿同步UID不一致")),
                )
                .child(
                    view()
                        .on_press(move || wish_sync_mode.set(wishes::REJECTED))
                        .child(text("模拟祈愿同步服务拒绝")),
                )
                .child(
                    view()
                        .on_press(move || wish_sync_mode.set(wishes::INVALID_RESPONSE))
                        .child(text("模拟祈愿同步响应异常")),
                )
                .child(
                    view()
                        .on_press(move || wish_sync_mode.set(wishes::HTTP_STATUS))
                        .child(text("模拟祈愿同步HTTP异常")),
                ),
        )
        .child(when(
            move || !wish_seed_status.get().is_empty(),
            move || text(move || wish_seed_status.get()),
        ))
        .child(text(move || launched.get()))
        .child(when(
            move || plugin_launch_controls.get(),
            move || {
                #[cfg(target_os = "windows")]
                let controls = {
                    let release_allow = plugin_pending_outcome.clone();
                    let release_deny = plugin_pending_outcome.clone();
                    let wait_pending = plugin_pending_outcome.clone();
                    let beta_dir = plugins_dir_beta.clone();
                    let beta_status = plugin_fixture_status;
                    Some(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                view()
                                    .on_press(move || {
                                        let result = write_beta_sub(&beta_dir);
                                        beta_status.set(
                                            result.err().unwrap_or_else(|| "已放入BetaSub".into()),
                                        );
                                    })
                                    .child(text("加Beta插件")),
                            )
                            .child(
                                view()
                                    .on_press(move || plugin_launch_mode.set(PluginLaunchOutcome::Succeed))
                                    .child(text("模拟插件注入成功")),
                            )
                            .child(
                                view()
                                    .on_press(move || plugin_launch_mode.set(PluginLaunchOutcome::CancelElevation))
                                    .child(text("模拟插件取消提权")),
                            )
                            .child(
                                view()
                                    .on_press(move || plugin_launch_mode.set(PluginLaunchOutcome::SuspendFailed))
                                    .child(text("模拟插件挂起创建失败")),
                            )
                            .child(
                                view()
                                    .on_press(move || plugin_launch_mode.set(PluginLaunchOutcome::PipelineFailed))
                                    .child(text("模拟插件注入异常")),
                            )
                            .child(
                                view()
                                    .on_press(move || {
                                        wait_pending.set(None);
                                        plugin_launch_mode.set(PluginLaunchOutcome::Pending);
                                    })
                                    .child(text("模拟插件等待提权")),
                            )
                            .child(
                                view()
                                    .on_press(move || release_allow.set(Some(true)))
                                    .child(text("放行插件提权")),
                            )
                            .child(
                                view()
                                    .on_press(move || release_deny.set(Some(false)))
                                    .child(text("拒绝插件提权")),
                            )
                            .child(text(move || format!("总游戏启动次数：{}", total_launches.get())))
                            .child(text(move || format!("常规启动次数：{}", normal_launches.get())))
                            .child(text(move || format!("注入启动请求：{}", plugin_launches.get())))
                            .child(when(
                                move || !injected_order.get().is_empty(),
                                move || text(move || format!("注入顺序：{}", injected_order.get())),
                            )),
                    )
                };
                #[cfg(not(target_os = "windows"))]
                let controls = None::<View>;
                view()
                    .gap_2()
                    .child(controls)
                    .child({
                        #[cfg(not(target_os = "windows"))]
                        {
                            Some(
                                view()
                                    .flex_row()
                                    .gap_2()
                                    .child(text(move || format!("总游戏启动次数：{}", total_launches.get())))
                                    .child(text(move || format!("常规启动次数：{}", normal_launches.get()))),
                            )
                        }
                        #[cfg(target_os = "windows")]
                        {
                            None::<View>
                        }
                    })
            },
        ))
        .child(when(
            move || !opened_directory.get().is_empty(),
            move || text(move || opened_directory.get()),
        ))
        .child(when(
            move || !plugin_fixture_status.get().is_empty(),
            move || text(move || plugin_fixture_status.get()),
        ))
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_fixture_file(path: &Path, contents: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(path, contents).map_err(|error| error.to_string())
}

fn utf16_le_bom(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

fn write_alpha_tool(plugins_dir: &Path) -> Result<(), String> {
    let alpha = plugins_dir.join("AlphaTool");
    write_fixture_file(
        &alpha.join("config.ini"),
        &utf16_le_bom(concat!(
            "; AlphaTool 用户配置\r\n",
            "[General]\r\n",
            "Name=AlphaTool\r\n",
            "Version=2.0\r\n",
            "[Fps]\r\n",
            "Name=帧率上限\r\n",
            "Description=解锁后的最高帧率\r\n",
            "Type=int\r\n",
            "Value=60\r\n",
            "[Boost]\r\n",
            "Name=性能模式\r\n",
            "Type=bool\r\n",
            "Value=true\r\n",
            "[Rate]\r\n",
            "Name=渲染倍率\r\n",
            "Type=float\r\n",
            "Value=1.5\r\n",
            "[Hotkey]\r\n",
            "Name=快捷按键\r\n",
            "Type=key\r\n",
            "Value=F8\r\n",
            "[Mode]\r\n",
            "Name=运行模式\r\n",
            "Type=enum\r\n",
            "Options=[{\"Value\":\"fast\",\"Label\":\"极速\"},{\"Value\":\"stable\",\"Label\":\"稳定\"}]\r\n",
            "Value=fast\r\n",
            "[Pad]\r\n",
            "Name=手柄按键\r\n",
            "Type=enum\r\n",
            "OptionsSource=gamepad\r\n",
            "Value=A\r\n",
            "[Note]\r\n",
            "Name=备注\r\n",
            "Type=string\r\n",
            "Value=默认文本\r\n",
            "[Broken]\r\n",
            "Name=损坏选项\r\n",
            "Type=enum\r\n",
            "Options=[not-json]\r\n",
            "Value=x\r\n",
        )),
    )?;
    write_fixture_file(&alpha.join("only.dll"), b"only-bytes")
}

fn write_beta_sub(plugins_dir: &Path) -> Result<(), String> {
    let beta = plugins_dir.join("BetaSub");
    write_fixture_file(
        &beta.join("config.ini"),
        b"[General]\r\nName=BetaSub\r\nFile=bin\\main.dll\r\n",
    )?;
    write_fixture_file(&beta.join("bin").join("main.dll"), b"beta-bytes")
}

fn ini_value<'a>(text: &'a str, section: &str) -> Option<&'a str> {
    let mut current = "";
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            current = &trimmed[1..trimmed.len() - 1];
        } else if current.eq_ignore_ascii_case(section)
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("Value")
        {
            return Some(value.trim());
        }
    }
    None
}

fn verify_alpha_config(plugins_dir: &Path) -> Result<String, String> {
    let bytes = std::fs::read(plugins_dir.join("AlphaTool").join("config.ini"))
        .map_err(|error| error.to_string())?;
    let bom = bytes.starts_with(&[0xFF, 0xFE]);
    let rest = bytes
        .strip_prefix(&[0xFF, 0xFE])
        .ok_or_else(|| "AlphaTool 配置缺少 UTF-16 LE BOM".to_owned())?;
    let (chunks, remainder) = rest.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err("AlphaTool 配置字节长度无效".into());
    }
    let units: Vec<u16> = chunks
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let text = String::from_utf16(&units).map_err(|error| error.to_string())?;
    let value = |section| ini_value(&text, section).unwrap_or("missing");
    Ok(format!(
        "插件配置：bom={bom} crlf={} comment={} fps={} boost={} rate={} hotkey={} mode={} pad={} note={} broken={}",
        text.contains("\r\n"),
        text.contains("; AlphaTool 用户配置"),
        value("Fps"),
        value("Boost"),
        value("Rate"),
        value("Hotkey"),
        value("Mode"),
        value("Pad"),
        value("Note"),
        value("Broken"),
    ))
}

fn populate_fixture_plugins(plugins_dir: &Path) -> Result<(), String> {
    let zed = plugins_dir.join("ZedPlugin");
    let mut zed_ini = vec![0xEF, 0xBB, 0xBF];
    zed_ini.extend_from_slice(
        "[general]\r\nname=主界面UI自定义\r\nversion=v1.2.0\r\ndeveloper=风间千雪\r\ndescription=隐藏界面元素\r\nfile=Entry.DLL\r\n".as_bytes(),
    );
    write_fixture_file(&zed.join("Config.ini"), &zed_ini)?;
    write_fixture_file(&zed.join("Entry.DLL"), b"entry-bytes")?;
    write_fixture_file(&zed.join("helper.dll"), b"helper-bytes")?;

    write_alpha_tool(plugins_dir)?;

    let missing_ini = plugins_dir.join("MissingIni");
    write_fixture_file(&missing_ini.join("only.dll"), b"no-ini")?;

    let missing_dll = plugins_dir.join("MissingDll");
    write_fixture_file(
        &missing_dll.join("config.ini"),
        b"[General]\r\nName=MissingDll\r\n",
    )?;

    let two_dlls = plugins_dir.join("TwoDlls");
    write_fixture_file(
        &two_dlls.join("config.ini"),
        b"[General]\r\nName=TwoDlls\r\n",
    )?;
    write_fixture_file(&two_dlls.join("a.dll"), b"a")?;
    write_fixture_file(&two_dlls.join("b.dll"), b"b")?;

    let unsafe_file = plugins_dir.join("UnsafeFile");
    write_fixture_file(
        &unsafe_file.join("config.ini"),
        b"[General]\r\nName=UnsafeFile\r\nFile=../evil.dll\r\n",
    )?;
    write_fixture_file(&unsafe_file.join("ok.dll"), b"ok")
}
