//! External `GGScanner` fallback for the dual-source transition.
//!
//! Built-in packet capture is the default source. This module keeps the external
//! process, HTTP snapshot and replay protections available as a fallback until
//! the built-in route passes real Windows 国服官服 validation.
//!
//! 后续立项引用位：真实版本验证记录通过后，按 ADR-0012 另立退役任务，整体移除
//! 进程检测、外部启动、HTTP 快照与端口设置；本票不执行移除动作。父规格见 #64。

mod detail;
mod protocol;
mod store;
mod ui;

use crate::{
    launcher::{DesktopHost, GameProcess, ScannerInstance, button},
    local_db::LocalDb,
    profile::Profile,
    role_data::{RoleDataChanges, RoleDataRevisions},
};
use nsh_core::{element::timer, prelude::*};
use protocol::{ReadError, Service, Snapshot};
use std::{
    cell::RefCell,
    future::pending,
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use store::Settings;
pub(crate) use store::SourceRoute;
use tokio::sync::oneshot;

const PREPARATION_LIMIT: Duration = Duration::from_secs(15);

pub(crate) const SCHEMA: &str = "
    CREATE TABLE scanner_settings (
        singleton INTEGER PRIMARY KEY CHECK(singleton=1),
        program TEXT NOT NULL, port INTEGER NOT NULL CHECK(port BETWEEN 1 AND 65535)
    );
    CREATE TABLE owned_characters (
        uid TEXT PRIMARY KEY NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        session TEXT NOT NULL, revision INTEGER NOT NULL,
        source_ms INTEGER NOT NULL, received_ms INTEGER NOT NULL, characters TEXT NOT NULL
    );";

/// Adds the persisted source route and the per-record source marker.
///
/// The stored route keys must stay in sync with `scanner::SourceRoute`.
pub(crate) const SOURCE_SCHEMA: &str = "
    ALTER TABLE owned_characters ADD COLUMN source TEXT NOT NULL DEFAULT 'builtin-capture'
        CHECK(source IN ('builtin-capture', 'external-scanner'));
    UPDATE owned_characters SET source = 'external-scanner' WHERE session <> 'builtin-capture';
    CREATE TABLE sync_source (
        singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
        source TEXT NOT NULL CHECK(source IN ('builtin-capture', 'external-scanner'))
    );
    INSERT INTO sync_source (singleton, source)
    SELECT 1, CASE
        WHEN EXISTS (SELECT 1 FROM scanner_settings) THEN 'external-scanner'
        ELSE 'builtin-capture'
    END;";

pub(crate) fn now_ms() -> Result<i64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .ok_or_else(|| "本机时间无效".into())
}

/// Saves a roster captured by the built-in packet pipeline for `uid`.
pub(crate) fn save_captured_roster(
    db: &LocalDb,
    uid: &str,
    characters: &serde_json::Value,
    source_ms: i64,
    received_ms: i64,
) -> Result<Option<Profile>, String> {
    let characters: Vec<protocol::Character> = serde_json::from_value(characters.clone())
        .map_err(|error| format!("内置抓包角色记录无效：{error}"))?;
    store::save_captured_roster(db, uid, &characters, source_ms, received_ms)
}

pub(crate) struct Sync {
    db: Result<LocalDb, String>,
    desktop: Rc<dyn DesktopHost>,
    profile: Signal<Profile>,
    revisions: RoleDataRevisions,
    phase: Signal<Phase>,
    interrupt: RefCell<Option<oneshot::Sender<()>>>,
    message: Signal<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Preparing,
    Launching,
    Synchronizing,
}

pub(crate) struct PreparedScan {
    service: Service,
    baseline: Option<Snapshot>,
    owned: Option<ScannerInstance>,
}

impl Sync {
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
            message: signal(String::new()),
        })
    }

    fn db(&self) -> Result<&LocalDb, String> {
        self.db.as_ref().map_err(Clone::clone)
    }

    /// Reports whether the persisted route selects the external fallback.
    ///
    /// The built-in capture runs by default; the external route only runs while
    /// the player explicitly keeps it selected during the dual-source transition.
    pub(crate) fn external_selected(&self) -> bool {
        self.db()
            .and_then(SourceRoute::load)
            .is_ok_and(|route| route == SourceRoute::ExternalScanner)
    }

    pub(crate) fn status(self: &Rc<Self>) -> impl IntoElement {
        let message = self.message;
        let phase = self.phase;
        let skip = self.clone();
        let cancel = self.clone();
        view()
            .gap_2()
            .style_when(move || message.get().is_empty(), Styled::hidden)
            .child(text(move || message.get()))
            .child(
                view()
                    .style_when(move || phase.get() != Phase::Preparing, Styled::hidden)
                    .child(button("直接启动游戏", move || {
                        skip.interrupt(Phase::Preparing);
                    })),
            )
            .child(
                view()
                    .style_when(move || phase.get() != Phase::Synchronizing, Styled::hidden)
                    .child(button("取消本次同步", move || {
                        cancel.interrupt(Phase::Synchronizing);
                    })),
            )
    }

    fn interrupt(&self, phase: Phase) {
        if self.phase.get_untracked() == phase
            && let Some(sender) = self.interrupt.take()
        {
            let _ = sender.send(());
        }
    }

    fn begin(&self, phase: Phase) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        self.interrupt.replace(Some(sender));
        self.phase.set(phase);
        receiver
    }

    /// Clears a previous run's status when another sync source takes over.
    pub(crate) fn reset(&self) {
        self.interrupt.take();
        self.phase.set(Phase::Idle);
        self.message.set(String::new());
    }

    pub(crate) fn finish(&self, message: impl Into<String>) {
        self.interrupt.take();
        self.phase.set(Phase::Idle);
        self.message.set(message.into());
    }

    pub(crate) fn enter_launching(&self) {
        self.interrupt.take();
        self.phase.set(Phase::Launching);
    }

    pub(crate) async fn prepare(&self) -> Option<PreparedScan> {
        let settings = match self.db().and_then(Settings::load) {
            Ok(Some(settings)) => settings,
            result => {
                self.message.set(
                    result
                        .err()
                        .map_or_else(String::new, |error| format!("扫描失败：{error}")),
                );
                return None;
            }
        };
        let skip = self.begin(Phase::Preparing);
        self.message.set("正在检查扫描连接".into());
        let mut owned = None;
        let preparation = tokio::select! {
            biased;
            _ = skip => Err("已跳过本次同步".into()),
            prepared = tokio::time::timeout(PREPARATION_LIMIT, self.prepare_service(&settings, &mut owned)) => {
                prepared
                    .unwrap_or_else(|_| Err("等待 GGScanner 原神管理服务就绪超时，请检查本机端口和持续同步设置".into()))
                    .map_err(|error| format!("扫描失败：{error}"))
            }
        };
        match preparation {
            Ok((service, baseline)) => Some(PreparedScan {
                service,
                baseline,
                owned,
            }),
            Err(message) => {
                drop(owned);
                self.finish(message);
                None
            }
        }
    }

    pub(crate) async fn track(
        &self,
        prepared: PreparedScan,
        started: Option<Result<i64, String>>,
        game: Result<Option<GameProcess>, ()>,
    ) {
        let Ok(game) = game else {
            self.finish("游戏启动失败，已结束本次同步");
            return;
        };
        let started = match started {
            Some(Ok(started)) => started,
            Some(Err(error)) => {
                self.finish(format!("扫描失败：{error}"));
                return;
            }
            None => {
                self.finish("扫描失败：缺少启动时间");
                return;
            }
        };
        let PreparedScan {
            service,
            baseline,
            owned: _owned,
        } = prepared;
        let cancel = self.begin(Phase::Synchronizing);
        self.message.set("等待本次登录的角色数据".into());
        let message = tokio::select! {
            biased;
            _ = cancel => "已取消本次同步".into(),
            () = game_exited(game) => "游戏已退出，已结束本次同步".into(),
            result = self.wait_for_login(&service, baseline.as_ref(), started) => {
                result.unwrap_or_else(|error| format!("扫描失败：{error}"))
            }
        };
        self.finish(message);
    }

    async fn prepare_service(
        &self,
        settings: &Settings,
        owned: &mut Option<ScannerInstance>,
    ) -> Result<(Service, Option<Snapshot>), String> {
        let service = Service::new(settings.port)?;
        match service.read().await {
            Ok(baseline) => return Ok((service, baseline)),
            Err(ReadError::Failed(error)) => return Err(error),
            Err(ReadError::Unavailable) => {}
        }
        settings.validate_program()?;
        self.message.set("正在准备 GGScanner".into());
        *owned = Some(self.desktop.start_scanner(&settings.program).await?);
        loop {
            match service.read().await {
                Ok(baseline) => return Ok((service, baseline)),
                Err(ReadError::Failed(error)) => return Err(error),
                Err(ReadError::Unavailable) => timer(Duration::from_millis(300)).await,
            }
        }
    }

    async fn wait_for_login(
        &self,
        service: &Service,
        baseline: Option<&Snapshot>,
        started: i64,
    ) -> Result<String, String> {
        self.message.set("等待本次登录的角色数据".into());
        let mut login: Option<(String, String)> = None;
        let mut last_revision = 0;
        for _ in 0..150 {
            timer(Duration::from_secs(2)).await;
            let Some(mut snapshot) = service.read().await.map_err(ReadError::message)? else {
                continue;
            };
            if baseline.is_some_and(|old| old.session_id == snapshot.session_id)
                || snapshot.updated_at < started
            {
                continue;
            }
            let identity = (snapshot.session_id.clone(), snapshot.uid().to_owned());
            if login.get_or_insert_with(|| identity.clone()) != &identity {
                return Err("登录会话已改变，请重新普通启动".into());
            }
            if snapshot.revision <= last_revision {
                continue;
            }
            last_revision = snapshot.revision;
            let received = now_ms()?;
            if snapshot.updated_at > received {
                return Err("GGScanner 的来源时间无效".into());
            }
            let Some(characters) = snapshot.characters()? else {
                self.message.set("等待本次登录的完整角色列表".into());
                continue;
            };
            if let Some(profile) = store::save_roster(self.db()?, &snapshot, &characters, received)?
            {
                self.profile.set(profile);
                self.revisions.notify(RoleDataChanges::roster());
                return Ok(format!(
                    "已同步 UID {} 的 {} 条已拥有角色记录",
                    snapshot.uid(),
                    characters.len()
                ));
            }
            return Ok("已保留本机最新的角色记录".into());
        }
        Err("等待本次登录的角色数据超时".into())
    }
}

async fn game_exited(game: Option<GameProcess>) {
    let Some(running) = game else {
        return pending().await;
    };
    while running() {
        timer(Duration::from_secs(1)).await;
    }
}
