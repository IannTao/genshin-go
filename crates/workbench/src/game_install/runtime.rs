//! Shared transaction runtime for directory-writing game tasks.
//!
//! Installation, incremental update, file repair, and preload all persist a
//! task journal, hold a per-task lock, probe write access before downloading,
//! wait for the game to exit, lock the game directory while rewriting files,
//! and back up/roll back changed files. This module owns those shared pieces
//! so the four Windows executors only describe their task-specific plans.

use super::{
    DIRECTORY_NAME,
    update::{ApplyRecord, RollbackAction},
    windows::{io_error, optional},
};
use crate::native_environment::is_process_elevated;
use genshin_go_core::local_db::{AppDataDir, atomic_write};
use serde::Serialize;
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

/// Name of the per-game-directory lock file shared with launch guards.
pub(super) const DIRECTORY_LOCK: &str = ".genshin-go-update.lock";

/// Which directory task owns a journal or requests a directory lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TaskKind {
    Install,
    Update,
    Repair,
    Preload,
}

impl TaskKind {
    const ALL: [Self; 4] = [Self::Install, Self::Update, Self::Repair, Self::Preload];

    const fn journal_name(self) -> &'static str {
        match self {
            Self::Install => "game-install.json",
            Self::Update => "game-update.json",
            Self::Repair => "game-verify.json",
            Self::Preload => "game-preload.json",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Install => "安装",
            Self::Update => "更新",
            Self::Repair => "修复",
            Self::Preload => "预下载",
        }
    }
}

/// Holds one task journal's exclusive lock until the task returns.
pub(super) struct TaskLock {
    _file: File,
}

/// Holds the game directory lock and removes the lock file when released.
pub(super) struct DirectoryLock {
    file: Option<File>,
    path: PathBuf,
}

impl Drop for DirectoryLock {
    fn drop(&mut self) {
        self.file.take();
        let _ = fs::remove_file(&self.path);
    }
}

/// Result of probing whether this process may write a game directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WriteAccess {
    /// Both the staging parent and the game directory accept a probe.
    pub(crate) writable: bool,
    /// This process already holds administrator rights.
    pub(crate) elevated: bool,
}

/// Outcome of the pre-download write permission check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WritePermission {
    Writable,
    NeedsElevation,
}

/// Outcome of waiting for the game process to exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WaitOutcome {
    Exited,
    Interrupted,
}

/// Per-task view of the shared journal, lock, and directory transaction state.
pub(super) struct DirectoryTaskRuntime {
    app_data: AppDataDir,
    kind: TaskKind,
}

impl DirectoryTaskRuntime {
    pub(super) fn new(app_data: &AppDataDir, kind: TaskKind) -> Self {
        Self {
            app_data: app_data.clone(),
            kind,
        }
    }

    pub(super) fn journal_path(&self) -> PathBuf {
        if self.kind == TaskKind::Install {
            self.app_data.install_journal_path()
        } else {
            self.app_data.root().join(self.kind.journal_name())
        }
    }

    /// Creates the data directory and exclusively locks this task's journal.
    pub(super) fn lock(&self) -> Result<TaskLock, String> {
        fs::create_dir_all(self.app_data.root()).map_err(io_error)?;
        let path = self.journal_path().with_extension("lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .map_err(io_error)?;
        file.try_lock().map_err(|error| {
            format!(
                "无法锁定本机{}任务，请在另一启动器停止{}后重试：{error}",
                self.kind.label(),
                self.kind.label()
            )
        })?;
        Ok(TaskLock { _file: file })
    }

    pub(super) fn read_bytes(&self) -> Result<Option<Vec<u8>>, String> {
        optional(fs::read(self.journal_path()))
    }

    pub(super) fn write<T: Serialize>(&self, journal: &T) -> Result<(), String> {
        let bytes = serde_json::to_vec(journal).map_err(|error| error.to_string())?;
        atomic_write(&self.journal_path(), &bytes)
    }

    pub(super) fn remove_journal(&self) {
        let _ = fs::remove_file(self.journal_path());
    }

    pub(super) fn cleanup_stage(stage: &Path) {
        let _ = fs::remove_dir_all(stage);
    }

    /// Refuses to start when another unfinished directory task owns `directory`.
    pub(super) fn ensure_directory_available(&self, directory: &Path) -> Result<(), String> {
        self.ensure_directory_available_allowing(directory, &[])
    }

    /// Like [`Self::ensure_directory_available`], ignoring an owning task that
    /// deliberately hands its staged resources to this task.
    pub(super) fn ensure_directory_available_allowing(
        &self,
        directory: &Path,
        allowed: &[TaskKind],
    ) -> Result<(), String> {
        for kind in TaskKind::ALL {
            if kind == self.kind || allowed.contains(&kind) {
                continue;
            }
            if let Some(pending) = self.pending_directory(kind)?
                && pending == directory
            {
                return Err(self.conflict_message(kind));
            }
        }
        Ok(())
    }

    fn conflict_message(&self, other: TaskKind) -> String {
        match other {
            TaskKind::Install => format!(
                "游戏目录存在未完成的安装任务，请先继续安装后再{}",
                self.kind.label()
            ),
            TaskKind::Update => format!(
                "游戏目录正在增量更新，请等待更新完成后再{}",
                self.kind.label()
            ),
            TaskKind::Repair => format!(
                "游戏目录正在校验修复，请等待修复完成或回退后再{}",
                self.kind.label()
            ),
            TaskKind::Preload => format!(
                "游戏目录有未完成的预下载任务，请先继续或清理预下载后再{}",
                self.kind.label()
            ),
        }
    }

    fn pending_directory(&self, kind: TaskKind) -> Result<Option<PathBuf>, String> {
        let runtime = Self::new(&self.app_data, kind);
        let Some(bytes) = runtime.read_bytes()? else {
            return Ok(None);
        };
        match kind {
            TaskKind::Install => {
                #[derive(serde::Deserialize)]
                struct Journal {
                    id: String,
                    parent: PathBuf,
                }
                let Ok(journal) = serde_json::from_slice::<Journal>(&bytes) else {
                    return Err("本机安装任务记录无效".into());
                };
                if !journal.parent.is_absolute()
                    || journal.id.is_empty()
                    || !journal.id.bytes().all(|byte| byte.is_ascii_digit())
                {
                    return Err("本机安装任务记录无效".into());
                }
                Ok(Some(journal.parent.join(DIRECTORY_NAME)))
            }
            TaskKind::Update | TaskKind::Preload => {
                #[derive(serde::Deserialize)]
                struct Journal {
                    id: String,
                    directory: PathBuf,
                }
                let Ok(journal) = serde_json::from_slice::<Journal>(&bytes) else {
                    let message = if kind == TaskKind::Update {
                        "本机更新任务记录无效"
                    } else {
                        "本机预下载任务记录无效"
                    };
                    return Err(message.into());
                };
                if !journal.directory.is_absolute()
                    || journal.id.is_empty()
                    || !journal.id.bytes().all(|byte| byte.is_ascii_digit())
                {
                    let message = if kind == TaskKind::Update {
                        "本机更新任务记录无效"
                    } else {
                        "本机预下载任务记录无效"
                    };
                    return Err(message.into());
                }
                Ok(Some(journal.directory))
            }
            TaskKind::Repair => {
                #[derive(serde::Deserialize)]
                struct Journal {
                    id: String,
                    directory: PathBuf,
                    #[serde(default)]
                    target: String,
                    #[serde(default)]
                    phase: String,
                }
                let Ok(journal) = serde_json::from_slice::<Journal>(&bytes) else {
                    // Repair drops unreadable journals so they never block work.
                    return Ok(None);
                };
                if !journal.directory.is_absolute()
                    || journal.id.is_empty()
                    || !journal.id.bytes().all(|byte| byte.is_ascii_digit())
                {
                    return Ok(None);
                }
                if journal.phase != "needs_elevation" && journal.target.trim().is_empty() {
                    return Ok(None);
                }
                Ok(Some(journal.directory))
            }
        }
    }

    /// Creates and removes probe directories in the staging parent and game
    /// directory, reporting whether this process may write both.
    pub(super) fn write_permission(
        stage_parent: &Path,
        directory: &Path,
    ) -> Result<WritePermission, String> {
        Self::write_permission_with(stage_parent, directory, &probe_write_access)
    }

    pub(super) fn write_permission_with(
        stage_parent: &Path,
        directory: &Path,
        probe: &dyn Fn(&Path, &Path) -> WriteAccess,
    ) -> Result<WritePermission, String> {
        let access = probe(stage_parent, directory);
        if access.writable {
            return Ok(WritePermission::Writable);
        }
        if access.elevated {
            log::warn!(
                "已提权仍无法写入游戏目录 {} 或暂存位置 {}",
                directory.display(),
                stage_parent.display()
            );
            return Err(format!(
                "仍无法写入游戏目录 {}：请检查目录权限、只读属性或以其他安装位置重新安装",
                directory.display()
            ));
        }
        log::info!(
            "目录任务需要管理员权限：目录 {}，暂存位置 {}",
            directory.display(),
            stage_parent.display()
        );
        Ok(WritePermission::NeedsElevation)
    }

    /// Waits until `game_running` reports false, calling `on_waiting` once if a
    /// wait is required so the caller can persist its waiting phase.
    pub(super) fn wait_for_game_exit(
        game_running: &dyn Fn() -> Result<bool, String>,
        interrupted: &dyn Fn() -> bool,
        on_waiting: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<WaitOutcome, String> {
        if !game_running()? {
            return Ok(WaitOutcome::Exited);
        }
        on_waiting()?;
        while game_running()? {
            if interrupted() {
                return Ok(WaitOutcome::Interrupted);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        Ok(WaitOutcome::Exited)
    }

    /// Exclusively locks the game directory for an apply/rollback phase.
    pub(super) fn lock_directory(directory: &Path) -> Result<DirectoryLock, String> {
        let path = directory.join(DIRECTORY_LOCK);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(io_error)?;
        file.try_lock()
            .map_err(|error| format!("游戏目录正在被其他任务使用：{error}"))?;
        Ok(DirectoryLock {
            file: Some(file),
            path,
        })
    }

    pub(super) fn remove_directory_lock(directory: &Path) {
        let _ = fs::remove_file(directory.join(DIRECTORY_LOCK));
    }
}

/// Creates and removes a probe directory, reporting whether it succeeded.
pub(super) fn probe_writable(directory: &Path) -> bool {
    let probe = directory.join(format!(".genshin-go-write-probe-{}", std::process::id()));
    match fs::create_dir(&probe) {
        Ok(()) => {
            let _ = fs::remove_dir(&probe);
            true
        }
        Err(error) => {
            log::debug!("目录不可写探测失败（{}）：{error}", directory.display());
            false
        }
    }
}

/// Probes the staging parent and game directory for write access.
pub(super) fn probe_write_access(stage_parent: &Path, directory: &Path) -> WriteAccess {
    WriteAccess {
        writable: probe_writable(stage_parent) && probe_writable(directory),
        elevated: is_process_elevated(),
    }
}

/// Computes a file's lower-case MD5 digest.
pub(super) fn file_md5(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(io_error)?;
    let mut context = md5::Context::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(io_error)?;
        if read == 0 {
            break;
        }
        context.consume(&buffer[..read]);
    }
    Ok(format!("{:x}", context.finalize()))
}

/// Copies one existing file to a backup, preferring a space-free hard link.
pub(super) fn backup_existing(path: &Path, backup: &Path) -> Result<Option<String>, String> {
    if optional(fs::symlink_metadata(path))?.is_none() {
        return Ok(None);
    }
    if optional(fs::symlink_metadata(backup))?.is_some() {
        fs::remove_file(backup).map_err(io_error)?;
    }
    fs::hard_link(path, backup)
        .or_else(|_| fs::copy(path, backup).map(drop))
        .map_err(|error| format!("无法备份 {}：{error}", path.display()))?;
    Ok(Some(backup.to_string_lossy().into_owned()))
}

/// Backs up one target and records how to restore or remove it on rollback.
pub(super) fn backup_record(
    directory: &Path,
    path: &str,
    backup: &Path,
    target_md5: String,
) -> Result<ApplyRecord, String> {
    let target = directory.join(path);
    let backup = backup_existing(&target, backup)?;
    Ok(ApplyRecord {
        path: path.to_owned(),
        existed: backup.is_some(),
        backup,
        target_md5,
    })
}

/// Executes the reverse-order rollback of recorded files, shared by update and repair.
pub(super) fn rollback_records(records: &[ApplyRecord], directory: &Path) -> Result<(), String> {
    let mut failures = Vec::new();
    for action in super::update::rollback_actions(records) {
        let result = match action {
            RollbackAction::Restore { path, backup } => {
                let target = directory.join(&path);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(io_error)?;
                }
                fs::rename(Path::new(&backup), &target).map_err(io_error)
            }
            RollbackAction::RemoveIfMatches { path, md5 } => {
                let target = directory.join(&path);
                match fs::symlink_metadata(&target) {
                    Ok(_) if file_md5(&target)? == md5.to_ascii_lowercase() => {
                        fs::remove_file(&target).map_err(io_error)
                    }
                    Ok(_) => Err(format!("{} 已被其他程序修改，未删除", target.display())),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Err(error) => Err(error.to_string()),
                }
            }
        };
        if let Err(error) = result {
            failures.push(error);
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("；"))
    }
}

/// Renames a verified staged replacement over its target.
pub(super) fn replace_file(staged: &Path, target: &Path) -> Result<(), String> {
    fs::rename(staged, target).map_err(io_error)
}
