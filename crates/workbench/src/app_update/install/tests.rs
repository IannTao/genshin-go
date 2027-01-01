//! Tests for staging, rollback archives, locking and the install helper.

use super::super::{
    AppUpdateService, InstallIntent, InstallOutcome, UpdatePhase, UpdateState, file_len,
};
use super::*;
use nsh_updater::install::Installation;
use std::error::Error;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Serializes tests that change process environment variables.
static ENV_LOCK: Mutex<()> = Mutex::new(());

/// One archive entry: its forward-slash path and contents.
type ZipEntry = (String, Vec<u8>);

/// Entries written into a test archive, in order.
type ZipEntries = Vec<ZipEntry>;

fn env_lock() -> MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

struct ApplyEnv {
    previous: Option<String>,
}

impl ApplyEnv {
    #[expect(
        unsafe_code,
        reason = "tests set a process environment variable to stage instead of install"
    )]
    fn set(value: &str) -> Self {
        let previous = std::env::var(APPLY_ENV).ok();
        unsafe { std::env::set_var(APPLY_ENV, value) };
        Self { previous }
    }
}

impl Drop for ApplyEnv {
    #[expect(
        unsafe_code,
        reason = "tests restore the process environment after staging instead of installing"
    )]
    fn drop(&mut self) {
        unsafe {
            match self.previous.take() {
                Some(value) => std::env::set_var(APPLY_ENV, value),
                None => std::env::remove_var(APPLY_ENV),
            }
        }
    }
}

fn sandbox(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/t01-fixtures")
        .join(format!(
            "app-update-install-{name}-{}-{unique}",
            std::process::id()
        ));
    fs::create_dir_all(&path)?;
    Ok(path)
}

fn app_tree(root: &Path, version: &str) -> Result<PathBuf, Box<dyn Error>> {
    let app_root = root.join("Genshin-Go");
    fs::create_dir_all(app_root.join("nsh/assets"))?;
    fs::create_dir_all(app_root.join("GenshinGoAgent"))?;
    fs::write(app_root.join("Genshin-Go.exe"), b"old executable")?;
    fs::write(
        app_root.join("nsh/app.json"),
        format!(r#"{{"id":"com.example.genshingo","version":"{version}"}}"#),
    )?;
    fs::write(
        app_root.join("nsh/assets/nsh-updater.json"),
        format!(r#"{{"id":"com.example.genshingo","version":"{version}"}}"#),
    )?;
    fs::write(app_root.join("nsh/bundle.nshc"), b"old bytecode")?;
    fs::write(app_root.join("nsh/icon.ico"), b"old icon")?;
    fs::write(
        app_root.join("GenshinGoAgent/GenshinGoAgent.dll"),
        b"old agent",
    )?;
    Ok(app_root)
}

fn resolved(app_root: &Path) -> ResolvedInstallation {
    let executable = app_root.join("Genshin-Go.exe");
    let installation = Installation::directory(app_root, &executable)
        .unwrap_or_else(|| panic!("测试安装目录无效：{}", app_root.display()));
    ResolvedInstallation {
        installation,
        root: app_root.to_owned(),
        executable,
    }
}

fn archive_entries(version: &str) -> ZipEntries {
    vec![
        (
            "Genshin-Go/Genshin-Go.exe".to_owned(),
            b"new executable".to_vec(),
        ),
        (
            "Genshin-Go/nsh/app.json".to_owned(),
            format!(r#"{{"id":"com.example.genshingo","version":"{version}"}}"#).into_bytes(),
        ),
        (
            "Genshin-Go/nsh/assets/nsh-updater.json".to_owned(),
            format!(r#"{{"id":"com.example.genshingo","version":"{version}"}}"#).into_bytes(),
        ),
        (
            "Genshin-Go/nsh/bundle.nshc".to_owned(),
            b"new bytecode".to_vec(),
        ),
        ("Genshin-Go/nsh/icon.ico".to_owned(), b"new icon".to_vec()),
        (
            "Genshin-Go/GenshinGoAgent/GenshinGoAgent.dll".to_owned(),
            b"new agent".to_vec(),
        ),
    ]
}

fn write_zip(path: &Path, entries: &[ZipEntry]) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(path)?;
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    for (name, bytes) in entries {
        writer.start_file(name.as_str(), options)?;
        writer.write_all(bytes)?;
    }
    writer.finish()?;
    Ok(())
}

fn write_archive(path: &Path, version: &str) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    write_zip(path, &archive_entries(version))
}

fn ready_state(archive: &Path, version: &str) -> UpdateState {
    UpdateState {
        phase: UpdatePhase::Ready,
        downloaded_version: Some(version.to_owned()),
        downloaded_path: Some(archive.to_string_lossy().into_owned()),
        sha256: Some(file_sha256(archive).unwrap_or_default()),
        total_bytes: Some(file_len(archive)),
        ..UpdateState::default()
    }
}

fn service(root: &Path) -> Result<AppUpdateService, Box<dyn Error>> {
    Ok(AppUpdateService::for_tests(
        root,
        "1.0.0",
        "http://127.0.0.1:9/latest.json",
    )?)
}

#[test]
fn file_sha256_matches_the_standard_abc_vector() -> Result<(), Box<dyn Error>> {
    let root = sandbox("sha256-vector")?;
    let file = root.join("abc.txt");
    fs::write(&file, b"abc")?;
    assert_eq!(
        file_sha256(&file)?,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    Ok(())
}

#[test]
fn install_transitions_ready_installing_done_and_writes_the_backup() -> Result<(), Box<dyn Error>> {
    let _lock = env_lock();
    let _env = ApplyEnv::set("noop");
    let root = sandbox("done")?;
    let app_root = app_tree(&root, "1.0.0")?;
    let archive = root.join("updates/1.0.1.zip");
    write_archive(&archive, "1.0.1")?;
    let service = service(&root)?;
    service.set_state(ready_state(&archive, "1.0.1"));

    let outcome = service.start_install(
        &resolved(&app_root),
        &archive,
        &InstallIntent::Update {
            version: Version::parse("1.0.1")?,
        },
    )?;

    assert_eq!(outcome, InstallOutcome::Simulated);
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::Done);
    assert_eq!(state.previous_version.as_deref(), Some("1.0.0"));
    let rollback = PathBuf::from(state.rollback_path.ok_or("应记录回滚包路径")?);
    assert_eq!(
        rollback.file_name().and_then(OsStr::to_str),
        Some("Genshin-Go-1.0.0.zip")
    );
    assert_eq!(
        state.rollback_sha256.as_deref(),
        Some(file_sha256(&rollback)?.as_str())
    );
    assert_eq!(
        fs::read(app_root.join("Genshin-Go.exe"))?,
        b"old executable"
    );
    let staged = fs::read_dir(&root)?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".nsh-updater-staged-")
        })
        .count();
    assert_eq!(staged, 0, "noop 安装不应留下暂存目录");
    Ok(())
}

#[test]
fn an_unwritable_directory_never_starts_an_install_or_elevation() -> Result<(), Box<dyn Error>> {
    let root = sandbox("readonly")?;
    // A parent directory that cannot be created makes `can_install()` false,
    // exactly like a protected Program Files location (without needing ACLs).
    let app_root = root.join("missing-parent/Genshin-Go");
    let executable = app_root.join("Genshin-Go.exe");
    let resolved = ResolvedInstallation {
        installation: Installation::directory(&app_root, &executable).ok_or("测试安装目录无效")?,
        root: app_root,
        executable,
    };
    let service = service(&root)?;
    let Err(error) = service.start_install(
        &resolved,
        &root.join("updates/1.0.1.zip"),
        &InstallIntent::Update {
            version: Version::parse("1.0.1")?,
        },
    ) else {
        panic!("不可写目录必须拒绝安装");
    };

    assert_eq!(error.kind(), UpdateFailureKind::ReadOnlyDirectory);
    assert!(
        error
            .player_message()
            .contains("当前目录不可写，请从发布页手动下载新版本"),
        "{error}"
    );
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::Failed);
    assert!(
        !root.join("updates/rollback").exists(),
        "不可写时不应开始备份"
    );
    Ok(())
}

#[test]
fn a_development_host_asks_for_a_manual_download() -> Result<(), Box<dyn Error>> {
    let root = sandbox("dev-host")?;
    let archive = root.join("updates/1.0.1.zip");
    write_archive(&archive, "1.0.1")?;
    let service = service(&root)?;
    service.set_state(ready_state(&archive, "1.0.1"));

    let Err(error) = service.install_downloaded() else {
        panic!("没有打包安装目录时必须拒绝应用内安装");
    };

    assert!(error.player_message().contains("手动下载"), "{error}");
    assert_eq!(service.state().phase, UpdatePhase::Failed);
    Ok(())
}

#[test]
fn a_rejected_archive_leaves_the_installed_app_untouched() -> Result<(), Box<dyn Error>> {
    let _lock = env_lock();
    let _env = ApplyEnv::set("noop");
    let root = sandbox("bad-archive")?;
    let app_root = app_tree(&root, "1.0.0")?;
    let before = fs::read(app_root.join("Genshin-Go.exe"))?;
    let archive = root.join("updates/1.0.1.zip");
    write_zip(
        &archive,
        &[(
            "Genshin-Go/nsh/app.json".to_owned(),
            b"{\"version\":\"1.0.1\"}".to_vec(),
        )],
    )?;
    let service = service(&root)?;
    service.set_state(ready_state(&archive, "1.0.1"));

    let Err(error) = service.start_install(
        &resolved(&app_root),
        &archive,
        &InstallIntent::Update {
            version: Version::parse("1.0.1")?,
        },
    ) else {
        panic!("缺少可执行文件的更新包必须被拒绝");
    };

    assert_eq!(error.kind(), UpdateFailureKind::InvalidArchive);
    assert!(error.detail().contains("缺少可执行文件"), "{error}");
    assert_eq!(fs::read(app_root.join("Genshin-Go.exe"))?, before);
    assert_eq!(
        fs::read(app_root.join("GenshinGoAgent/GenshinGoAgent.dll"))?,
        b"old agent"
    );
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::Failed);
    assert_eq!(state.failure, Some(UpdateFailureKind::InvalidArchive));
    assert_eq!(state.message.as_deref(), Some(error.player_message()));
    assert!(state.previous_version.is_none(), "被拒绝的包不应写回滚记录");
    assert!(
        !root.join("updates/rollback/Genshin-Go-1.0.0.zip").exists(),
        "坏包应在备份前被拒绝"
    );
    Ok(())
}

#[test]
fn traversal_archives_are_rejected_before_staging_or_backup() -> Result<(), Box<dyn Error>> {
    let _lock = env_lock();
    let _env = ApplyEnv::set("noop");
    let root = sandbox("traversal")?;
    let app_root = app_tree(&root, "1.0.0")?;
    let before = fs::read(app_root.join("Genshin-Go.exe"))?;
    let archive = root.join("updates/1.0.1.zip");
    write_zip(
        &archive,
        &[
            (
                "Genshin-Go/Genshin-Go.exe".to_owned(),
                b"new executable".to_vec(),
            ),
            ("Genshin-Go/../evil.txt".to_owned(), b"evil".to_vec()),
        ],
    )?;
    let service = service(&root)?;
    service.set_state(ready_state(&archive, "1.0.1"));

    let Err(error) = service.start_install(
        &resolved(&app_root),
        &archive,
        &InstallIntent::Update {
            version: Version::parse("1.0.1")?,
        },
    ) else {
        panic!("穿越路径的更新包必须在 stage 前被拒绝");
    };

    assert!(error.detail().contains("穿越路径"), "{error}");
    assert_eq!(fs::read(app_root.join("Genshin-Go.exe"))?, before);
    assert_eq!(service.state().phase, UpdatePhase::Failed);
    assert!(
        !root.join("updates/rollback").exists(),
        "穿越路径应在备份前被拒绝"
    );
    let staged = fs::read_dir(&root)?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".nsh-updater-staged-")
        })
        .count();
    assert_eq!(staged, 0, "被拒绝的更新包不得进入暂存");
    Ok(())
}

#[test]
fn a_stage_failure_keeps_the_current_install_and_reports_failed() -> Result<(), Box<dyn Error>> {
    let _lock = env_lock();
    let _env = ApplyEnv::set("noop");
    let root = sandbox("stage-failure")?;
    let app_root = app_tree(&root, "1.0.0")?;
    let archive = root.join("updates/1.0.1.zip");
    // Audit only checks entry names; Windows refuses to create a file with
    // `<` on extraction, so `stage` fails after the install was announced.
    let mut entries = archive_entries("1.0.1");
    entries.push(("Genshin-Go/nsh/bad<name>.txt".to_owned(), b"x".to_vec()));
    write_zip(&archive, &entries)?;
    let service = service(&root)?;
    service.set_state(ready_state(&archive, "1.0.1"));

    let Err(error) = service.start_install(
        &resolved(&app_root),
        &archive,
        &InstallIntent::Update {
            version: Version::parse("1.0.1")?,
        },
    ) else {
        panic!("损坏的更新包必须让 stage 失败");
    };

    assert_eq!(error.kind(), UpdateFailureKind::Helper);
    assert!(error.detail().contains("安装更新失败"), "{error}");
    assert_eq!(
        fs::read(app_root.join("Genshin-Go.exe"))?,
        b"old executable"
    );
    assert_eq!(service.state().phase, UpdatePhase::Failed);
    let persisted: UpdateState =
        serde_json::from_slice(&fs::read(root.join("updates/state.json"))?)?;
    assert_eq!(persisted.phase, UpdatePhase::Failed);
    let staged = fs::read_dir(&root)?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".nsh-updater-staged-")
        })
        .count();
    assert_eq!(staged, 0, "失败的暂存目录必须被删除");
    Ok(())
}

#[test]
fn audit_rejects_traversal_absolute_and_link_entries() -> Result<(), Box<dyn Error>> {
    let root = sandbox("audit")?;
    let app_root = app_tree(&root, "1.0.0")?;
    let resolved = resolved(&app_root);
    let cases: Vec<(&str, ZipEntries)> = vec![
        (
            "穿越路径",
            vec![
                ("Genshin-Go/Genshin-Go.exe".to_owned(), b"x".to_vec()),
                ("Genshin-Go/../evil.txt".to_owned(), b"evil".to_vec()),
            ],
        ),
        ("绝对路径", vec![("/evil.exe".to_owned(), b"evil".to_vec())]),
        (
            "两个根目录",
            vec![
                ("Genshin-Go/Genshin-Go.exe".to_owned(), b"x".to_vec()),
                ("Other/app.exe".to_owned(), b"x".to_vec()),
            ],
        ),
    ];
    let expected = Version::parse("1.0.1")?;
    for (name, entries) in cases {
        let archive = root.join("audit/rejected.zip");
        write_zip(&archive, &entries)?;
        assert!(
            audit_archive(&resolved, &archive, &expected, ArchiveMode::Update).is_err(),
            "{name} 应被拒绝"
        );
    }
    Ok(())
}

#[test]
fn audit_rejects_symlinks_and_oversized_entries() -> Result<(), Box<dyn Error>> {
    let root = sandbox("audit-limits")?;
    let app_root = app_tree(&root, "1.0.0")?;
    let resolved = resolved(&app_root);

    let symlink = root.join("audit/link.zip");
    fs::create_dir_all(root.join("audit"))?;
    {
        let file = File::create(&symlink)?;
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default().system(zip::System::Unix);
        writer.add_symlink("Genshin-Go/Genshin-Go.exe", "target", options)?;
        writer.finish()?;
    }
    let expected = Version::parse("1.0.1")?;
    assert!(
        audit_archive(&resolved, &symlink, &expected, ArchiveMode::Update).is_err(),
        "符号链接条目应被拒绝"
    );

    let many = root.join("audit/many.zip");
    let entries = (0..3)
        .map(|index| (format!("Genshin-Go/file-{index}.txt"), b"x".to_vec()))
        .chain(std::iter::once((
            "Genshin-Go/Genshin-Go.exe".to_owned(),
            b"x".to_vec(),
        )))
        .collect::<Vec<_>>();
    write_zip(&many, &entries)?;
    assert_eq!(MAX_ENTRIES, 5000);
    assert_eq!(MAX_UNPACKED, 2 * 1024 * 1024 * 1024);
    assert!(
        audit_archive_with_limits(
            &resolved,
            &many,
            &expected,
            ArchiveMode::Update,
            2,
            MAX_UNPACKED
        )
        .is_err(),
        "条目上限应被强制执行"
    );
    assert!(
        audit_archive_with_limits(
            &resolved,
            &many,
            &expected,
            ArchiveMode::Update,
            MAX_ENTRIES,
            3
        )
        .is_err(),
        "解压体积上限应被强制执行"
    );
    Ok(())
}

#[test]
fn backup_round_trip_keeps_one_archive_and_verifies_its_hash() -> Result<(), Box<dyn Error>> {
    let root = sandbox("backup")?;
    let app_root = app_tree(&root, "1.0.0")?;
    fs::write(app_root.join(".nsh-updater-old-999-Genshin-Go.exe"), b"old")?;
    fs::create_dir_all(app_root.join("plugins"))?;
    fs::write(app_root.join("plugins/kept.dll"), b"plugin")?;
    let rollback = root.join("updates/rollback");

    let first = backup_current(&app_root, &rollback, &Version::parse("1.0.0")?)?;
    assert_eq!(
        first.path.file_name().and_then(OsStr::to_str),
        Some("Genshin-Go-1.0.0.zip")
    );
    assert_eq!(first.sha256, file_sha256(&first.path)?);
    let mut zip = zip::ZipArchive::new(File::open(&first.path)?)?;
    let mut names = Vec::new();
    for index in 0..zip.len() {
        let entry = zip.by_index(index)?;
        names.push(entry.name()?.into_owned());
    }
    assert!(names.contains(&"Genshin-Go/Genshin-Go.exe".to_owned()));
    assert!(names.contains(&"Genshin-Go/nsh/app.json".to_owned()));
    assert!(names.contains(&"Genshin-Go/nsh/bundle.nshc".to_owned()));
    assert!(names.contains(&"Genshin-Go/GenshinGoAgent/GenshinGoAgent.dll".to_owned()));
    assert!(
        names.iter().all(|name| !name.contains(".nsh-updater-")),
        "暂存与旧文件不应进入回滚包：{names:?}"
    );

    let second = backup_current(&app_root, &rollback, &Version::parse("1.0.1")?)?;
    assert!(!first.path.exists(), "只保留最近一份回滚包");
    assert!(second.path.exists());
    verify_rollback(&second.path, &second.sha256, &Version::parse("1.0.1")?)?;

    fs::write(&second.path, b"tampered")?;
    assert!(
        verify_rollback(&second.path, &second.sha256, &Version::parse("1.0.1")?).is_err(),
        "回滚包被替换后必须拒绝"
    );
    Ok(())
}

#[test]
fn consumed_archive_state_is_cleared_for_updates_and_rollbacks() {
    let archive = Path::new("C:/updates/1.0.1.zip");
    let rollback = Path::new("C:/updates/rollback/Genshin-Go-1.0.0.zip");
    let mut state = UpdateState {
        downloaded_version: Some("1.0.1".into()),
        downloaded_path: Some(archive.to_string_lossy().into_owned()),
        sha256: Some("a".repeat(64)),
        downloaded_bytes: 10,
        previous_version: Some("1.0.0".into()),
        rollback_path: Some(rollback.to_string_lossy().into_owned()),
        rollback_sha256: Some("b".repeat(64)),
        ..UpdateState::default()
    };

    assert!(mark_archive_consumed(&mut state, archive));
    assert!(state.downloaded_version.is_none());
    assert!(state.downloaded_path.is_none());
    assert!(state.sha256.is_none());
    assert_eq!(state.downloaded_bytes, 0);
    assert_eq!(state.previous_version.as_deref(), Some("1.0.0"));

    assert!(!mark_archive_consumed(&mut state, rollback));
    assert!(state.previous_version.is_none());
    assert!(state.rollback_path.is_none());
    assert!(state.rollback_sha256.is_none());
}

#[test]
fn startup_cleanup_keeps_the_newest_rollback_archive() -> Result<(), Box<dyn Error>> {
    let root = sandbox("cleanup-rollback")?;
    let rollback = root.join("updates/rollback");
    fs::create_dir_all(&rollback)?;
    let older = rollback.join("Genshin-Go-1.0.0.zip");
    let newer = rollback.join("Genshin-Go-1.0.1.zip");
    fs::write(&older, b"older")?;
    fs::write(&newer, b"newer")?;
    let old_time = SystemTime::now()
        .checked_sub(Duration::from_hours(1))
        .ok_or("时间计算失败")?;
    File::options()
        .write(true)
        .open(&older)?
        .set_modified(old_time)?;

    cleanup_rollbacks(&rollback);

    assert!(newer.is_file(), "启动清理必须保留最新回滚包");
    assert!(!older.exists(), "启动清理应删除较旧的回滚包");
    Ok(())
}

#[test]
fn isolated_data_dir_refuses_install_rollback_and_helper_without_touching_install()
-> Result<(), Box<dyn Error>> {
    let root = sandbox("isolated")?;
    let app_root = app_tree(&root, "1.0.1")?;
    let archive = root.join("updates/1.0.1.zip");
    write_archive(&archive, "1.0.1")?;
    let service = AppUpdateService::for_tests_with_isolation(
        &root,
        "1.0.1",
        "http://127.0.0.1:9/latest.json",
        true,
    )?;
    service.set_state(ready_state(&archive, "1.0.1"));

    let Err(error) = service.install_downloaded() else {
        panic!("隔离数据目录不得替换启动器程序目录");
    };
    assert_eq!(error.kind(), UpdateFailureKind::UnsupportedInstall);
    assert!(
        error.detail().contains("当前运行方式不支持应用内更新"),
        "{error}"
    );
    assert_eq!(
        fs::read(app_root.join("Genshin-Go.exe"))?,
        b"old executable"
    );
    assert!(
        !root.join("updates/rollback").exists(),
        "拒绝安装前不得写入回滚包"
    );

    let rollback_archive = root.join("updates/rollback/Genshin-Go-1.0.0.zip");
    write_archive(&rollback_archive, "1.0.0")?;
    let Err(error) = service.start_install(
        &resolved(&app_root),
        &rollback_archive,
        &InstallIntent::Rollback {
            version: Version::parse("1.0.0")?,
        },
    ) else {
        panic!("隔离数据目录不得执行回滚");
    };
    assert_eq!(error.kind(), UpdateFailureKind::UnsupportedInstall);
    assert!(
        error.detail().contains("当前运行方式不支持应用内更新"),
        "{error}"
    );

    let Err(error) = helper_inner_with_isolation(999_999, &archive, true) else {
        panic!("隔离数据目录不得运行应用更新助手");
    };
    assert_eq!(error.kind(), UpdateFailureKind::UnsupportedInstall);
    assert!(error.detail().contains("更新助手"), "{error}");
    Ok(())
}

#[test]
fn rollback_uses_the_same_install_path_and_keeps_the_app() -> Result<(), Box<dyn Error>> {
    let _lock = env_lock();
    let _env = ApplyEnv::set("noop");
    let root = sandbox("rollback")?;
    let app_root = app_tree(&root, "1.0.1")?;
    let rollback = root.join("updates/rollback/Genshin-Go-1.0.0.zip");
    write_archive(&rollback, "1.0.0")?;
    let sha256 = file_sha256(&rollback)?;
    verify_rollback(&rollback, &sha256, &Version::parse("1.0.0")?)?;

    let service = service(&root)?;
    service.set_state(UpdateState {
        phase: UpdatePhase::Ready,
        previous_version: Some("1.0.0".into()),
        rollback_path: Some(rollback.to_string_lossy().into_owned()),
        rollback_sha256: Some(sha256),
        ..UpdateState::default()
    });

    assert!(
        service.rollback().is_err(),
        "测试宿主没有打包安装目录，手动回滚应要求从发布页重装"
    );
    let outcome = service.start_install(
        &resolved(&app_root),
        &rollback,
        &InstallIntent::Rollback {
            version: Version::parse("1.0.0")?,
        },
    )?;
    assert_eq!(outcome, InstallOutcome::Simulated);
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::Done);
    assert_eq!(
        fs::read(app_root.join("Genshin-Go.exe"))?,
        b"old executable"
    );
    Ok(())
}

#[test]
fn startup_turns_an_interrupted_install_into_a_failure() -> Result<(), Box<dyn Error>> {
    let root = sandbox("interrupted")?;
    let service = service(&root)?;
    service.set_state(UpdateState {
        phase: UpdatePhase::Installing,
        ..UpdateState::default()
    });
    service.cleanup();
    let state = service.state();
    assert_eq!(state.phase, UpdatePhase::Failed);
    assert_eq!(state.failure, Some(UpdateFailureKind::InterruptedInstall));
    assert_eq!(
        state.message.as_deref(),
        Some("上次更新安装未完成，当前版本仍可使用")
    );
    Ok(())
}

#[test]
fn install_lock_refuses_a_live_owner_and_takes_over_a_dead_one() -> Result<(), Box<dyn Error>> {
    let root = sandbox("lock")?;
    let path = root.join("updates/.lock");
    fs::create_dir_all(root.join("updates"))?;
    fs::write(&path, std::process::id().to_string())?;
    assert!(
        InstallLock::acquire(&path).is_err(),
        "活着的进程持有更新锁时应拒绝"
    );

    fs::write(&path, u32::MAX.to_string())?;
    let lock = InstallLock::acquire(&path)?;
    assert!(path.is_file());
    drop(lock);
    assert!(!path.exists(), "释放后应删除更新锁");

    fs::write(&path, u32::MAX.to_string())?;
    remove_stale_lock(&path);
    assert!(!path.exists(), "启动清理应删除已退出进程的更新锁");
    Ok(())
}

#[test]
fn waiting_for_a_parent_handles_dead_and_live_pids() {
    assert!(wait_for_parent_exit(u32::MAX, Duration::from_millis(200)).is_ok());
    assert!(wait_for_parent_exit(0, Duration::from_millis(200)).is_ok());
    let live = wait_for_parent_exit(std::process::id(), Duration::from_millis(80));
    assert!(live.is_err(), "不能把自己当成已退出的父进程");
}

#[test]
fn update_swaps_executable_and_bytecode_as_one_batch() -> Result<(), Box<dyn Error>> {
    let _lock = env_lock();
    let _env = ApplyEnv::set("real");
    let root = sandbox("swap-batch")?;
    let app_root = app_tree(&root, "1.0.0")?;
    let archive = root.join("updates/1.0.1.zip");
    write_archive(&archive, "1.0.1")?;

    apply_installation(&resolved(&app_root), &archive)?;

    assert_eq!(
        fs::read(app_root.join("Genshin-Go.exe"))?,
        b"new executable"
    );
    assert_eq!(fs::read(app_root.join("nsh/bundle.nshc"))?, b"new bytecode");
    assert_eq!(fs::read(app_root.join("nsh/icon.ico"))?, b"new icon");
    assert_eq!(
        fs::read(app_root.join("GenshinGoAgent/GenshinGoAgent.dll"))?,
        b"new agent"
    );
    assert_eq!(
        fs::read_to_string(app_root.join("nsh/app.json"))?,
        r#"{"id":"com.example.genshingo","version":"1.0.1"}"#
    );
    assert_eq!(
        fs::read_to_string(app_root.join("nsh/assets/nsh-updater.json"))?,
        r#"{"id":"com.example.genshingo","version":"1.0.1"}"#
    );
    let leftovers = fs::read_dir(&root)?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".nsh-updater-")
        })
        .count();
    assert_eq!(leftovers, 0, "成功替换后不应遗留暂存目录");
    Ok(())
}

#[test]
fn rollback_restores_executable_and_bytecode_together() -> Result<(), Box<dyn Error>> {
    let _lock = env_lock();
    let _env = ApplyEnv::set("real");
    let root = sandbox("rollback-batch")?;
    let app_root = app_tree(&root, "1.0.1")?;
    let rollback = root.join("updates/rollback/Genshin-Go-1.0.0.zip");
    write_archive(&rollback, "1.0.0")?;

    apply_installation(&resolved(&app_root), &rollback)?;

    assert_eq!(
        fs::read(app_root.join("Genshin-Go.exe"))?,
        b"new executable"
    );
    assert_eq!(fs::read(app_root.join("nsh/bundle.nshc"))?, b"new bytecode");
    assert_eq!(
        fs::read_to_string(app_root.join("nsh/app.json"))?,
        r#"{"id":"com.example.genshingo","version":"1.0.0"}"#
    );
    assert_eq!(
        fs::read_to_string(app_root.join("nsh/assets/nsh-updater.json"))?,
        r#"{"id":"com.example.genshingo","version":"1.0.0"}"#
    );
    Ok(())
}

#[test]
fn midway_swap_failure_restores_executable_and_bytecode() -> Result<(), Box<dyn Error>> {
    let root = sandbox("swap-failure")?;
    let app_root = app_tree(&root, "1.0.0")?;
    let archive = root.join("updates/1.0.1.zip");
    write_archive(&archive, "1.0.1")?;
    let resolved = resolved(&app_root);
    let staged = resolved.installation.stage(&archive)?;

    let scratch = fs::read_dir(&root)?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(".nsh-updater-staged-"))
        })
        .ok_or("未找到暂存目录")?;
    let staged_new = scratch.join("Genshin-Go");
    // NSH 0.12 renames every old entry aside before moving the new tree in, so
    // a same-name directory is no longer a conflict. A pre-existing backup
    // entry is skipped by that pass; giving the new tree an entry of the same
    // name still makes moving the new tree in fail after the old entries were
    // moved aside, which exercises the rollback path.
    fs::write(
        staged_new.join(".nsh-updater-old-1-conflict"),
        b"new blocker",
    )?;
    let blocker = app_root.join(".nsh-updater-old-1-conflict");
    fs::create_dir(&blocker)?;
    fs::write(blocker.join("kept.txt"), b"old blocker")?;

    let Err(error) = staged.finish() else {
        return Err("冲突条目应让批量替换失败".into());
    };
    assert_ne!(error.to_string(), "");

    assert_eq!(
        fs::read(app_root.join("Genshin-Go.exe"))?,
        b"old executable",
        "半途失败必须恢复主程序"
    );
    assert_eq!(
        fs::read(app_root.join("nsh/bundle.nshc"))?,
        b"old bytecode",
        "半途失败必须恢复字节码包"
    );
    assert_eq!(
        fs::read_to_string(app_root.join("nsh/app.json"))?,
        r#"{"id":"com.example.genshingo","version":"1.0.0"}"#
    );
    assert_eq!(
        fs::read_to_string(app_root.join("nsh/assets/nsh-updater.json"))?,
        r#"{"id":"com.example.genshingo","version":"1.0.0"}"#
    );
    assert_eq!(
        fs::read(app_root.join("GenshinGoAgent/GenshinGoAgent.dll"))?,
        b"old agent"
    );
    assert!(
        !scratch.exists(),
        "替换失败后暂存目录必须被清理：{}",
        scratch.display()
    );
    Ok(())
}

#[test]
fn swap_replaces_conflicting_entries_and_cleans_the_old_ones() -> Result<(), Box<dyn Error>> {
    let root = sandbox("swap-conflict")?;
    let app_root = app_tree(&root, "1.0.0")?;
    let archive = root.join("updates/1.0.1.zip");
    write_archive(&archive, "1.0.1")?;
    let staged = resolved(&app_root).installation.stage(&archive)?;
    let scratch = fs::read_dir(&root)?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(".nsh-updater-staged-"))
        })
        .ok_or("未找到暂存目录")?;
    let staged_new = scratch.join("Genshin-Go");
    fs::write(staged_new.join(".nsh-updater-old-conflict"), b"new file")?;
    let conflict = app_root.join(".nsh-updater-old-conflict");
    fs::create_dir(&conflict)?;
    fs::write(conflict.join("kept.txt"), b"old dir")?;

    staged.finish()?;

    assert_eq!(
        fs::read(app_root.join(".nsh-updater-old-conflict"))?,
        b"new file",
        "新条目应替换同名旧目录"
    );
    assert_eq!(
        fs::read(app_root.join("Genshin-Go.exe"))?,
        b"new executable"
    );
    assert_eq!(fs::read(app_root.join("nsh/bundle.nshc"))?, b"new bytecode");
    assert!(!scratch.exists(), "替换成功后暂存目录应被清理");
    Ok(())
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the table lists every rejected archive shape in one place"
)]
fn corrupt_or_mismatched_archives_are_rejected_before_backup() -> Result<(), Box<dyn Error>> {
    let _lock = env_lock();
    let _env = ApplyEnv::set("noop");
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("not a zip", b"not a zip".to_vec(), "有效 zip"),
        (
            "missing bytecode",
            {
                let mut entries = archive_entries("1.0.1");
                entries.retain(|(name, _)| !name.ends_with("bundle.nshc"));
                zip_bytes(&entries)?
            },
            "字节码包",
        ),
        (
            "empty bytecode",
            {
                let mut entries = archive_entries("1.0.1");
                for (name, bytes) in &mut entries {
                    if name.ends_with("bundle.nshc") {
                        bytes.clear();
                    }
                }
                zip_bytes(&entries)?
            },
            "字节码包为空",
        ),
        (
            "missing agent",
            {
                let mut entries = archive_entries("1.0.1");
                entries.retain(|(name, _)| !name.ends_with("GenshinGoAgent.dll"));
                zip_bytes(&entries)?
            },
            "游戏内代理",
        ),
        (
            "metadata version mismatch",
            {
                let mut entries = archive_entries("1.0.1");
                for (name, bytes) in &mut entries {
                    if name.ends_with("nsh/app.json") {
                        *bytes = br#"{"id":"com.example.genshingo","version":"1.0.2"}"#.to_vec();
                    }
                }
                zip_bytes(&entries)?
            },
            "元数据版本不一致",
        ),
        (
            "target version mismatch",
            zip_bytes(&archive_entries("1.0.2"))?,
            "与目标版本",
        ),
        (
            "wrong app id",
            {
                let mut entries = archive_entries("1.0.1");
                for (name, bytes) in &mut entries {
                    if name.ends_with("nsh/assets/nsh-updater.json") {
                        *bytes = br#"{"id":"com.example.other","version":"1.0.1"}"#.to_vec();
                    }
                }
                zip_bytes(&entries)?
            },
            "应用 id",
        ),
    ];
    for (index, (name, bytes, expected_detail)) in cases.into_iter().enumerate() {
        let root = sandbox(&format!("corrupt-{index}"))?;
        let app_root = app_tree(&root, "1.0.0")?;
        let archive = root.join("updates/1.0.1.zip");
        fs::create_dir_all(root.join("updates"))?;
        fs::write(&archive, &bytes)?;
        let service = service(&root)?;
        service.set_state(ready_state(&archive, "1.0.1"));

        let Err(error) = service.start_install(
            &resolved(&app_root),
            &archive,
            &InstallIntent::Update {
                version: Version::parse("1.0.1")?,
            },
        ) else {
            return Err(format!("{name} 应被拒绝").into());
        };
        assert!(
            error.kind() == UpdateFailureKind::InvalidArchive || name == "not a zip",
            "{name}: {error:?}"
        );
        assert!(
            error.detail().contains(expected_detail),
            "{name}: 缺少诊断 {expected_detail}：{}",
            error.detail()
        );
        assert_eq!(
            fs::read(app_root.join("Genshin-Go.exe"))?,
            b"old executable",
            "{name}: 主程序不得改变"
        );
        assert_eq!(
            fs::read(app_root.join("nsh/bundle.nshc"))?,
            b"old bytecode",
            "{name}: 字节码包不得改变"
        );
        assert_eq!(
            fs::read_to_string(app_root.join("nsh/app.json"))?,
            r#"{"id":"com.example.genshingo","version":"1.0.0"}"#
        );
        assert_eq!(service.state().phase, UpdatePhase::Failed);
        assert_eq!(
            service.state().failure,
            Some(UpdateFailureKind::InvalidArchive)
        );
        assert!(
            !root.join("updates/rollback").exists(),
            "{name}: 拒绝前不得写入回滚包"
        );
    }
    Ok(())
}

fn zip_bytes(entries: &[ZipEntry]) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in entries {
            writer.start_file(name.as_str(), options)?;
            writer.write_all(bytes)?;
        }
        writer.finish()?;
    }
    Ok(cursor.into_inner())
}

#[test]
fn rollback_may_restore_a_pre_tsx_archive_without_bytecode() -> Result<(), Box<dyn Error>> {
    let root = sandbox("legacy-rollback")?;
    let app_root = app_tree(&root, "1.0.1")?;
    let resolved = resolved(&app_root);
    let archive = root.join("updates/rollback/Genshin-Go-1.0.0.zip");
    let mut entries = archive_entries("1.0.0");
    entries.retain(|(name, _)| !name.ends_with("bundle.nshc"));
    write_zip(&archive, &entries)?;
    let version = Version::parse("1.0.0")?;

    audit_archive(&resolved, &archive, &version, ArchiveMode::Rollback)?;
    let error = audit_archive(&resolved, &archive, &version, ArchiveMode::Update)
        .err()
        .ok_or("下载更新缺少字节码包时必须拒绝")?;
    assert_eq!(error.kind(), UpdateFailureKind::InvalidArchive);
    Ok(())
}
