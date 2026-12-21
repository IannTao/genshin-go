//! Runs one built-in packet capture sync around an ordinary game launch.
//!
//! Capture starts before the game so the login handshake can be observed. The
//! verified login UID owns the data: every category is saved as soon as it
//! arrives, a new login clears earlier aggregation, and the sync stops by
//! itself once all four categories are in. Cancel, skip, game exit, and launch
//! failure keep whatever was already saved.

mod diagnosis;
mod store;

#[cfg(test)]
mod tests;

use std::{
    cell::RefCell,
    fmt::Write as _,
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use nsh_core::{element::timer, prelude::*};
use tokio::sync::oneshot;

use genshin_go_ui::components::button;

use crate::error_text::{Notice, danger, status_notice};
use crate::{
    capture::{game_data::GameData, login_keys::DispatchKeys, pipeline::Pipeline, source},
    launcher::{CaptureSession, CapturedFrame, DesktopHost, GameProcess},
    local_db::LocalDb,
    profile::Profile,
    role_data::{RoleDataChanges, RoleDataRevisions},
};

use diagnosis::{ACHIEVEMENT_GUIDE, Diagnosis};
use store::{Counts, Saved, Saver};

const PREPARATION_LIMIT: Duration = Duration::from_secs(15);
const SYNC_LIMIT: Duration = Duration::from_secs(300);
/// A short quiet period after the four categories arrive lets split inventory
/// batches merge before the sync stops by itself.
const SETTLE_LIMIT: Duration = Duration::from_millis(800);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Preparing,
    Launching,
    Synchronizing,
}

/// A ready capture source and its decoding assets for one launch.
pub(crate) struct Prepared {
    session: CaptureSession,
    keys: DispatchKeys,
    data: GameData,
    started: i64,
}

/// Why one synchronizing pass ended.
enum Stop {
    Complete,
    SourceEnded,
    Cancelled,
    GameExited,
    TimedOut,
    Failed(String),
}

/// Built-in capture state machine for the ordinary launch flow.
pub(crate) struct Sync {
    db: Result<LocalDb, String>,
    desktop: Rc<dyn DesktopHost>,
    profile: Signal<Profile>,
    revisions: RoleDataRevisions,
    phase: Signal<Phase>,
    interrupt: RefCell<Option<oneshot::Sender<()>>>,
    message: Signal<Option<Notice>>,
}

impl Sync {
    /// Creates the built-in capture state machine for the launch workbench.
    pub(crate) fn new(
        db: Result<LocalDb, String>,
        desktop: Rc<dyn DesktopHost>,
        profile: Signal<Profile>,
        revisions: RoleDataRevisions,
    ) -> Rc<Self> {
        Rc::new(Self {
            db,
            desktop,
            profile,
            revisions,
            phase: signal(Phase::Idle),
            interrupt: RefCell::new(None),
            message: signal(None),
        })
    }

    fn db(&self) -> Result<&LocalDb, String> {
        self.db.as_ref().map_err(Clone::clone)
    }

    /// Renders the current sync status with its skip and cancel controls.
    pub(crate) fn status(self: &Rc<Self>) -> View {
        let message = self.message;
        let phase = self.phase;
        let skip = self.clone();
        let cancel = self.clone();
        view()
            .gap_2()
            .style_when(move || message.get().is_none(), Styled::hidden)
            .child(status_notice(message))
            .child(genshin_go_ui::keyboard::with_scope(
                move || phase.get() == Phase::Preparing,
                move || {
                    view()
                        .style_when(move || phase.get() != Phase::Preparing, Styled::hidden)
                        .child(button("直接启动游戏", move || {
                            skip.interrupt(Phase::Preparing);
                        }))
                },
            ))
            .child(genshin_go_ui::keyboard::with_scope(
                move || phase.get() == Phase::Synchronizing,
                move || {
                    view()
                        .style_when(move || phase.get() != Phase::Synchronizing, Styled::hidden)
                        .child(button("取消本次同步", move || {
                            cancel.interrupt(Phase::Synchronizing);
                        }))
                },
            ))
    }

    fn interrupt(&self, phase: Phase) {
        if self.phase.get_untracked() == phase
            && let Some(sender) = self.interrupt.take()
        {
            let _ = sender.send(());
        }
    }

    /// Returns the current capture phase key for the TSX bridge.
    pub(crate) fn phase_key(&self) -> &'static str {
        match self.phase.get() {
            Phase::Idle => "idle",
            Phase::Preparing => "preparing",
            Phase::Launching => "launching",
            Phase::Synchronizing => "synchronizing",
        }
    }

    /// Returns the current capture notice for the TSX bridge.
    pub(crate) fn message_snapshot(&self) -> Option<Notice> {
        self.message.get()
    }

    /// Skips the preparation window and launches the game immediately.
    pub(crate) fn interrupt_preparing(&self) {
        self.interrupt(Phase::Preparing);
    }

    /// Cancels the active synchronization while keeping saved categories.
    pub(crate) fn interrupt_synchronizing(&self) {
        self.interrupt(Phase::Synchronizing);
    }

    fn begin(&self, phase: Phase) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        self.interrupt.replace(Some(sender));
        self.phase.set(phase);
        receiver
    }

    /// Ends the current phase and reports its outcome on the home page.
    pub(crate) fn finish(&self, notice: Notice) {
        self.interrupt.take();
        self.phase.set(Phase::Idle);
        self.message.set(Some(notice));
    }

    /// Marks the launch step between preparation and synchronization.
    pub(crate) fn enter_launching(&self) {
        self.interrupt.take();
        self.phase.set(Phase::Launching);
    }

    /// Starts the capture source and loads the decoding assets, if the player
    /// does not skip preparation first.
    pub(crate) async fn prepare(self: &Rc<Self>) -> Option<Prepared> {
        if self.phase.get_untracked() != Phase::Idle {
            return None;
        }
        let skip = self.begin(Phase::Preparing);
        self.message.set(Some(Notice::info("正在准备内置抓包监听")));
        let prepared = tokio::select! {
            biased;
            _ = skip => Err(Notice::info("已跳过本次同步")),
            result = tokio::time::timeout(PREPARATION_LIMIT, self.load()) => match result {
                Ok(Ok(prepared)) => Ok(prepared),
                Ok(Err(error)) => Err(danger(Diagnosis::not_started(&error))),
                Err(_) => Err(danger(Diagnosis::not_started(&format!(
                    "等待监听就绪超过 {} 秒",
                    PREPARATION_LIMIT.as_secs()
                )))),
            },
        };
        match prepared {
            Ok(prepared) => Some(prepared),
            Err(notice) => {
                self.finish(notice);
                None
            }
        }
    }

    async fn load(&self) -> Result<Prepared, String> {
        let db = self.db()?;
        let keys =
            DispatchKeys::load_default().map_err(|error| format!("登录密钥加载失败：{error}"))?;
        for warning in keys.report().warnings() {
            log::warn!("{warning}");
        }
        let (session, loaded) = tokio::join!(
            source::start(self.desktop.clone()),
            GameData::load(db.app_data())
        );
        log::info!("内置抓包游戏数据表来源：{:?}", loaded.source);
        if let Some(warning) = loaded.warning {
            log::warn!("{warning}");
        }
        Ok(Prepared {
            session: session?,
            keys,
            data: loaded.data,
            started: now_ms()?,
        })
    }

    /// Consumes the prepared source after the game launch attempt.
    pub(crate) async fn track(&self, prepared: Prepared, game: Result<Option<GameProcess>, ()>) {
        let Ok(game) = game else {
            self.finish(Notice::danger("游戏启动失败，已结束本次同步"));
            return;
        };
        let Ok(db) = self.db().cloned() else {
            self.finish(Notice::danger("内置抓包同步失败：本机数据不可用"));
            return;
        };
        let mut runner = Runner::new(db, prepared, self.profile, self.revisions, self.message);
        let cancel = self.begin(Phase::Synchronizing);
        runner.waiting();
        let stop = tokio::select! {
            biased;
            _ = cancel => Stop::Cancelled,
            () = game_exited(game) => Stop::GameExited,
            () = timer(SYNC_LIMIT) => Stop::TimedOut,
            result = runner.wait_for_data() => match result {
                Ok(stop) => stop,
                Err(error) => Stop::Failed(error),
            },
        };
        let flush = runner.finish_saving();
        self.finish(stop.describe(&runner, flush.err()));
    }
}

/// Reads captured frames until every category arrives or the source ends.
struct Runner {
    session: CaptureSession,
    pipeline: Pipeline,
    saver: Saver,
    profile: Signal<Profile>,
    revisions: RoleDataRevisions,
    message: Signal<Option<Notice>>,
    last_generation: u64,
    uid: Option<u32>,
    transport_error: Option<String>,
}

impl Runner {
    fn new(
        db: LocalDb,
        prepared: Prepared,
        profile: Signal<Profile>,
        revisions: RoleDataRevisions,
        message: Signal<Option<Notice>>,
    ) -> Self {
        let pipeline = Pipeline::new(prepared.data, &prepared.keys);
        Self {
            session: prepared.session,
            pipeline,
            saver: Saver::new(db, prepared.started),
            profile,
            revisions,
            message,
            last_generation: 0,
            uid: None,
            transport_error: None,
        }
    }

    fn diagnosis(&self) -> Diagnosis {
        Diagnosis::new(
            self.pipeline.frames(),
            self.pipeline.decrypted(),
            self.pipeline.handshake_events(),
            self.pipeline.uid(),
            self.pipeline.received(),
            self.transport_error.clone(),
        )
    }

    fn waiting(&self) {
        self.message
            .set(Some(Notice::info(self.diagnosis().waiting())));
    }

    fn complete(&self) -> bool {
        let received = self.pipeline.received();
        self.pipeline.uid().is_some()
            && received.items
            && received.characters
            && received.achievements
    }

    async fn wait_for_data(&mut self) -> Result<Stop, String> {
        loop {
            if self.complete() {
                let frame = tokio::select! {
                    biased;
                    frame = self.next_frame() => frame,
                    () = timer(SETTLE_LIMIT) => return Ok(Stop::Complete),
                };
                match frame? {
                    Some(frame) => self.receive(frame.bytes().to_vec())?,
                    None => return Ok(Stop::SourceEnded),
                }
            } else {
                match self.next_frame().await? {
                    Some(frame) => self.receive(frame.bytes().to_vec())?,
                    None => return Ok(Stop::SourceEnded),
                }
            }
        }
    }

    async fn next_frame(&mut self) -> Result<Option<CapturedFrame>, String> {
        match self.session.next_frame().await {
            Ok(frame) => Ok(frame),
            Err(error) => {
                self.transport_error = Some(error.clone());
                Err(error)
            }
        }
    }

    fn receive(&mut self, frame: Vec<u8>) -> Result<(), String> {
        let login = match self.pipeline.receive_frame(frame) {
            Ok(login) => login,
            Err(error) => {
                let error = format!("登录响应无法验证：{error}");
                self.transport_error = Some(error.clone());
                return Err(error);
            }
        };
        if let Some(response) = login {
            log::debug!("内置抓包登录响应使用密钥编号 {}", response.key_id());
            self.uid = Some(response.uid());
        }
        let Some(uid) = self.pipeline.uid() else {
            self.waiting();
            return Ok(());
        };
        if self.take_generation() {
            self.save(uid)?;
        } else {
            self.waiting();
        }
        Ok(())
    }

    fn finish_saving(&mut self) -> Result<(), String> {
        let Some(uid) = self.pipeline.uid() else {
            return Ok(());
        };
        if self.take_generation() {
            self.save(uid)?;
        }
        Ok(())
    }

    fn take_generation(&mut self) -> bool {
        let generation = self.pipeline.generation();
        if generation == self.last_generation {
            return false;
        }
        self.last_generation = generation;
        true
    }

    fn save(&mut self, uid: u32) -> Result<(), String> {
        let export = self.pipeline.export();
        for warning in export.warnings() {
            log::warn!("{warning}");
        }
        let saved = self
            .saver
            .save(&export, self.pipeline.received(), &uid.to_string())?;
        self.apply(saved, uid);
        Ok(())
    }

    fn apply(&mut self, saved: Saved, uid: u32) {
        if let Some(profile) = saved.profile {
            self.profile.set(profile);
        }
        if saved.changes != RoleDataChanges::none() {
            self.revisions.notify(saved.changes);
            let mut message = format!("正在同步 UID {uid}：{}", counts_line(&self.saver));
            if !self.pipeline.received().achievements {
                message.push('；');
                message.push_str(ACHIEVEMENT_GUIDE);
            }
            self.message.set(Some(Notice::info(message)));
        }
    }

    fn summary(&self) -> String {
        let Some(uid) = self.uid.or(self.pipeline.uid()) else {
            return "本次登录未捕获可验证的游戏 UID".into();
        };
        let received = self.pipeline.received();
        if !(received.items || received.characters || received.achievements) {
            return format!("已捕获登录 UID {uid}，未收到可保存的数据");
        }
        let mut summary = format!("已同步 UID {uid}：{}", counts_line(&self.saver));
        let times: Vec<String> = self
            .saver
            .updated()
            .map(|(category, at)| format!("{} {}", category.label(), clock(at)))
            .collect();
        if !times.is_empty() {
            summary.push_str("；更新时间 ");
            summary.push_str(&times.join("、"));
            summary.push_str("（本地时间）");
        }
        summary
    }
}

fn counts_line(saver: &Saver) -> String {
    let counts = saver.counts();
    format!(
        "角色 {}，武器 {}，圣遗物 {}，成就 {}",
        counts.characters, counts.weapons, counts.artifacts, counts.achievements
    )
}

fn clock(millis: i64) -> String {
    chrono::DateTime::from_timestamp_millis(millis).map_or_else(
        || "未知时间".to_owned(),
        |time| {
            time.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        },
    )
}

impl Stop {
    fn describe(&self, runner: &Runner, flush_error: Option<String>) -> Notice {
        describe_stop(
            self,
            &runner.summary(),
            &runner.diagnosis(),
            runner.saver.counts(),
            runner.complete(),
            flush_error,
        )
    }
}

enum NoticeKind {
    Info,
    Success,
    Warning,
    Danger,
}

fn describe_stop(
    stop: &Stop,
    summary: &str,
    diagnosis: &Diagnosis,
    counts: Counts,
    complete: bool,
    flush_error: Option<String>,
) -> Notice {
    let mut message = summary.to_owned();
    let partial = Diagnosis::partial_note(counts);
    match stop {
        Stop::Complete => {
            message.push_str("；四类已收齐，本次同步已结束");
        }
        Stop::SourceEnded if complete => {
            message.push_str("；四类已收齐，本次同步已结束");
        }
        Stop::SourceEnded => {
            message.push_str("；内置抓包未再收到数据，已结束本次同步");
            append_note(&mut message, partial.as_deref());
        }
        Stop::Cancelled => {
            message.push_str("；已取消本次同步");
            append_note(&mut message, partial.as_deref());
        }
        Stop::GameExited => {
            message.push_str("；游戏已退出，已结束本次同步");
            append_note(&mut message, partial.as_deref());
        }
        Stop::TimedOut => {
            let _ = write!(
                message,
                "；等待内置抓包数据超时（{} 秒），已结束本次同步；请确认游戏已登录并保持运行",
                SYNC_LIMIT.as_secs()
            );
            append_note(&mut message, partial.as_deref());
            log::debug!("内置抓包超时诊断：{}", diagnosis.full(counts));
        }
        Stop::Failed(error) => {
            message = format!("内置抓包同步失败：{error}；{summary}");
        }
    }
    let mut kind = match stop {
        Stop::Complete => NoticeKind::Success,
        Stop::SourceEnded | Stop::GameExited if complete => NoticeKind::Success,
        Stop::SourceEnded | Stop::GameExited => NoticeKind::Warning,
        Stop::Cancelled => NoticeKind::Info,
        Stop::TimedOut | Stop::Failed(_) => NoticeKind::Danger,
    };
    if let Some(error) = flush_error {
        message.push_str("；最后一批数据保存失败：");
        message.push_str(&error);
        kind = NoticeKind::Danger;
    }
    match kind {
        NoticeKind::Info => Notice::info(message),
        NoticeKind::Success => Notice::success(message),
        NoticeKind::Warning => Notice::warning(message),
        NoticeKind::Danger => danger(message),
    }
}

fn append_note(message: &mut String, note: Option<&str>) {
    if let Some(note) = note {
        message.push('；');
        message.push_str(note);
    }
}

pub(super) fn now_ms() -> Result<i64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| i64::try_from(duration.as_millis()).ok())
        .ok_or_else(|| "本机时间无效".into())
}

async fn game_exited(game: Option<GameProcess>) {
    let Some(running) = game else {
        std::future::pending::<()>().await;
        return;
    };
    while running() {
        timer(Duration::from_secs(1)).await;
    }
}
