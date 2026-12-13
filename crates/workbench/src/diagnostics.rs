//! Local-only diagnostics export.
//!
//! The exported ZIP contains the newest local log files plus a small
//! environment summary. Everything is redacted with the same rules the logger
//! applies at write time, and the archive is only written where the player
//! chooses: this module performs no network requests and uploads nothing.

use crate::logging::{LOG_FILE_LIMIT_BYTES, LOG_RETENTION, redact_text};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
};

const ARCHIVE_PREFIX: &str = "genshin-go-diagnostics-";
const MAX_SCANNED_ENTRIES: usize = 200_000;

/// Everything the exporter needs, owned so it can move to a blocking thread.
pub(crate) struct DiagnosticsRequest {
    /// Application data directory (`%LOCALAPPDATA%\Genshin-Go`).
    pub app_data: PathBuf,
    /// Version shown on the About page.
    pub app_version: String,
    /// Human-readable operating-system description.
    pub system: String,
    /// Current encyclopedia pack version, when one is loaded.
    pub encyclopedia_version: Option<String>,
}

/// Result of clearing the persisted application-update state.
pub(crate) struct ResetOutcome {
    /// Whether `updates/state.json` existed and was removed.
    pub removed: bool,
    /// Number of downloaded archives left in the `updates` directory.
    pub archives: usize,
}

/// Writes a diagnostics archive to `destination` and returns its path.
pub(crate) fn export(request: &DiagnosticsRequest, destination: &Path) -> Result<PathBuf, String> {
    let result = write_archive(request, destination);
    if result.is_err() {
        let _ = fs::remove_file(destination);
    }
    result.map(|()| destination.to_path_buf())
}

fn write_archive(request: &DiagnosticsRequest, destination: &Path) -> Result<(), String> {
    let logs_dir = request.app_data.join("logs");
    let (data_bytes, data_files) = directory_size(&request.app_data);
    let environment = json!({
        "generated_at": chrono::Utc::now().to_rfc3339(),
        "app_version": request.app_version,
        "system": request.system,
        "data_dir_bytes": data_bytes,
        "data_dir_files": data_files,
        "encyclopedia_version": request.encyclopedia_version,
        "update": update_status(&request.app_data),
        "logs": {
            "file_limit_bytes": LOG_FILE_LIMIT_BYTES,
            "retention": LOG_RETENTION,
        },
        "privacy": "日志与诊断包只保存在本机，不会上传。",
    });
    let environment_bytes = serde_json::to_vec_pretty(&environment)
        .map_err(|error| format!("无法生成诊断信息：{}", crate::error_text::json(&error)))?;

    if let Some(parent) = destination.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建保存目录：{}", crate::error_text::io(&error)))?;
    }
    let file = File::create(destination)
        .map_err(|error| format!("无法创建诊断包：{}", crate::error_text::io(&error)))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    write_entry(&mut zip, options, "environment.json", &environment_bytes)?;
    write_entry(
        &mut zip,
        options,
        "README.txt",
        diagnostics_readme().as_bytes(),
    )?;

    let logs = log_contents(&logs_dir);
    if logs.is_empty() {
        write_entry(
            &mut zip,
            options,
            "logs/README.txt",
            b"No local log files were present when this archive was created.\n",
        )?;
    }
    for (name, contents) in logs {
        write_entry(
            &mut zip,
            options,
            &format!("logs/{name}"),
            contents.as_bytes(),
        )?;
    }
    zip.finish().map_err(|error| {
        log::warn!("完成诊断包失败：{error}");
        "诊断包写入失败，请检查保存位置后重试。".to_owned()
    })?;
    Ok(())
}

/// Runs [`export`] off the UI thread and returns the written path.
pub(crate) async fn export_async(
    request: DiagnosticsRequest,
    destination: PathBuf,
) -> Result<PathBuf, String> {
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        return runtime
            .spawn_blocking(move || export(&request, &destination))
            .await
            .map_err(|error| format!("诊断导出任务失败：{error}"))?;
    }
    let (sender, receiver) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("genshin-go-diagnostics".into())
        .spawn(move || {
            let _ = sender.send(export(&request, &destination));
        })
        .map_err(|error| format!("无法启动诊断导出：{error}"))?;
    receiver
        .await
        .map_err(|error| format!("诊断导出任务中断：{error}"))?
}

/// Removes the persisted update state while keeping downloaded archives.
pub(crate) fn reset_update_state(app_data: &Path) -> Result<ResetOutcome, String> {
    let updates = app_data.join("updates");
    let archives = fs::read_dir(&updates).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
            })
            .count()
    });
    let removed = match fs::remove_file(updates.join("state.json")) {
        Ok(()) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => {
            return Err(format!(
                "无法重置更新状态：{}",
                crate::error_text::io(&error)
            ));
        }
    };
    Ok(ResetOutcome { removed, archives })
}

/// Suggests a stable file name for the save dialog.
pub(crate) fn suggested_archive_name() -> String {
    format!(
        "{ARCHIVE_PREFIX}{}.zip",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    )
}

fn write_entry(
    zip: &mut zip::ZipWriter<File>,
    options: zip::write::SimpleFileOptions,
    name: &str,
    bytes: &[u8],
) -> Result<(), String> {
    zip.start_file(name, options).map_err(|error| {
        log::warn!("写入诊断包条目失败：{error}");
        "诊断包写入失败，请检查保存位置后重试。".to_owned()
    })?;
    zip.write_all(bytes).map_err(|error| {
        log::warn!("写入诊断包内容失败：{error}");
        "诊断包写入失败，请检查保存位置后重试。".to_owned()
    })
}

fn log_contents(directory: &Path) -> Vec<(String, String)> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("log"))
        })
        .collect();
    files.sort();
    let skip = files.len().saturating_sub(LOG_RETENTION);
    files
        .into_iter()
        .skip(skip)
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_owned();
            let mut bytes = Vec::new();
            File::open(path).ok()?.read_to_end(&mut bytes).ok()?;
            let text = String::from_utf8_lossy(&bytes);
            Some((name, redact_text(&text)))
        })
        .collect()
}

fn update_status(app_data: &Path) -> Value {
    let path = app_data.join("updates").join("state.json");
    let Ok(bytes) = fs::read(&path) else {
        return json!({ "phase": "none", "message": "尚未检查" });
    };
    let Ok(state) = serde_json::from_slice::<Value>(&bytes) else {
        return json!({ "phase": "unknown", "message": "更新状态文件无法解析" });
    };
    json!({
        "phase": state.get("phase").and_then(Value::as_str).unwrap_or("idle"),
        "version": state.get("version").cloned().unwrap_or(Value::Null),
        "last_check_at": state.get("last_check_at").cloned().unwrap_or(Value::Null),
        "downloaded_version": state.get("downloaded_version").cloned().unwrap_or(Value::Null),
        "message": state
            .get("message")
            .and_then(Value::as_str)
            .map_or_default(redact_text),
    })
}

fn directory_size(root: &Path) -> (u64, u64) {
    let mut bytes = 0_u64;
    let mut files = 0_u64;
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0_usize;
    while let Some(directory) = stack.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            visited = visited.saturating_add(1);
            if visited > MAX_SCANNED_ENTRIES {
                return (bytes, files);
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file()
                && let Ok(metadata) = entry.metadata()
            {
                bytes = bytes.saturating_add(metadata.len());
                files = files.saturating_add(1);
            }
        }
    }
    (bytes, files)
}

fn diagnostics_readme() -> String {
    format!(
        "Genshin-Go 本机诊断包\n\
         ===================\n\
         \n\
         本压缩包只保存在你选择的位置，不会上传到任何服务器。\n\
         \n\
         内容：\n\
         - environment.json：应用版本、系统版本、数据目录体积、资料包版本与更新状态。\n\
         - logs/：最近 {LOG_RETENTION} 份本机日志（单文件上限 {} MiB，按天与大小轮转）。\n\
         \n\
         导出前会再次应用与日志写入相同的脱敏规则：Cookie、stoken、授权头、\n\
         完整 UID 与代理地址都已替换为 [REDACTED] / [UID] / [ADDRESS]。\n",
        LOG_FILE_LIMIT_BYTES / (1024 * 1024)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn sandbox(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/t01-fixtures")
            .join(format!(
                "diagnostics-{name}-{}-{unique}",
                std::process::id()
            ));
        fs::create_dir_all(&path)?;
        Ok(path)
    }

    fn read_zip(path: &Path) -> Result<Vec<(String, String)>, Box<dyn std::error::Error>> {
        let file = File::open(path)?;
        let mut archive = zip::ZipArchive::new(file)?;
        let mut entries = Vec::new();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            let name = entry.name()?.into_owned();
            let mut contents = String::new();
            entry.read_to_string(&mut contents)?;
            entries.push((name, contents));
        }
        Ok(entries)
    }

    fn request(root: &Path) -> DiagnosticsRequest {
        DiagnosticsRequest {
            app_data: root.to_path_buf(),
            app_version: "9.8.7".to_owned(),
            system: "Windows 11 Pro (build 26100)".to_owned(),
            encyclopedia_version: Some("7.2.0".to_owned()),
        }
    }

    #[test]
    fn export_contains_environment_and_redacted_logs() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("export")?;
        let logs = root.join("logs");
        fs::create_dir_all(&logs)?;
        fs::write(
            logs.join("genshin-go-2026-12-12.log"),
            concat!(
                "2026-12-12T00:00:00.000Z [INFO] genshin: ",
                "Cookie: account_id=100000001; cookie_token=SECRETCOOKIE\n",
                "2026-12-12T00:00:01.000Z [WARN] genshin: ",
                "stoken=SECRETSTOKEN UID 123456789 proxy=10.1.2.3:8080\n"
            ),
        )?;
        fs::create_dir_all(root.join("updates"))?;
        fs::write(
            root.join("updates").join("state.json"),
            br#"{"phase":"available","version":"1.0.1","last_check_at":1700000000,"message":"Bearer SECRETBEARER"}"#,
        )?;
        let destination = root.join("out").join("diagnostics.zip");

        export(&request(&root), &destination)?;

        let entries = read_zip(&destination)?;
        let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names.first(), Some(&"environment.json"));
        assert!(names.contains(&"README.txt"), "{names:?}");
        assert!(
            names.contains(&"logs/genshin-go-2026-12-12.log"),
            "{names:?}"
        );

        let environment = entries
            .iter()
            .find(|(name, _)| name == "environment.json")
            .map(|(_, contents)| contents)
            .ok_or("missing environment.json")?;
        assert!(environment.contains("\"app_version\": \"9.8.7\""));
        assert!(environment.contains("Windows 11 Pro"));
        assert!(environment.contains("\"encyclopedia_version\": \"7.2.0\""));
        assert!(environment.contains("\"phase\": \"available\""));

        let log = entries
            .iter()
            .find(|(name, _)| name == "logs/genshin-go-2026-12-12.log")
            .map(|(_, contents)| contents)
            .ok_or("missing log entry")?;
        for secret in [
            "SECRETCOOKIE",
            "SECRETSTOKEN",
            "SECRETBEARER",
            "123456789",
            "10.1.2.3:8080",
        ] {
            assert!(!log.contains(secret), "log leaked {secret}: {log}");
            assert!(
                !environment.contains(secret),
                "environment leaked {secret}: {environment}"
            );
        }
        assert!(log.contains("[REDACTED]"));
        assert!(log.contains("[UID]"));
        Ok(())
    }

    #[test]
    fn export_without_logs_still_records_the_environment() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = sandbox("empty")?;
        let destination = root.join("diagnostics.zip");
        export(&request(&root), &destination)?;
        let entries = read_zip(&destination)?;
        let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
        assert!(names.contains(&"logs/README.txt"), "{names:?}");
        let environment = entries
            .iter()
            .find(|(name, _)| name == "environment.json")
            .map(|(_, contents)| contents)
            .ok_or("missing environment.json")?;
        assert!(environment.contains("\"phase\": \"none\""));
        Ok(())
    }

    #[test]
    fn export_failure_cleans_up_and_reports_the_error() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("export-failure")?;
        let blocked = root.join("blocked");
        fs::write(&blocked, b"not a directory")?;
        let destination = blocked.join("diagnostics.zip");
        let Err(error) = export(&request(&root), &destination) else {
            panic!("creating an archive below a file must fail");
        };
        assert!(error.contains("无法创建保存目录"), "{error}");
        assert!(!destination.exists());
        Ok(())
    }

    #[test]
    fn export_keeps_only_the_newest_log_files() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("retention")?;
        let logs = root.join("logs");
        fs::create_dir_all(&logs)?;
        for day in 1..=9 {
            fs::write(
                logs.join(format!("genshin-go-2026-12-{day:02}.log")),
                format!("day {day}"),
            )?;
        }
        let destination = root.join("diagnostics.zip");
        export(&request(&root), &destination)?;
        let entries = read_zip(&destination)?;
        let names: Vec<&str> = entries
            .iter()
            .map(|(name, _)| name.as_str())
            .filter(|name| name.starts_with("logs/genshin-go-"))
            .collect();
        assert_eq!(names.len(), LOG_RETENTION, "{names:?}");
        assert!(
            names.contains(&"logs/genshin-go-2026-12-09.log"),
            "{names:?}"
        );
        assert!(
            !names.contains(&"logs/genshin-go-2026-12-02.log"),
            "{names:?}"
        );
        Ok(())
    }

    #[test]
    fn resetting_update_state_keeps_downloaded_archives() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = sandbox("reset")?;
        let updates = root.join("updates");
        fs::create_dir_all(&updates)?;
        fs::write(updates.join("state.json"), b"{}")?;
        fs::write(updates.join("1.0.1.zip"), b"archive")?;

        let outcome = reset_update_state(&root)?;
        assert!(outcome.removed);
        assert_eq!(outcome.archives, 1);
        assert!(!updates.join("state.json").exists());
        assert!(updates.join("1.0.1.zip").is_file());

        let again = reset_update_state(&root)?;
        assert!(!again.removed);
        assert_eq!(again.archives, 1);

        fs::create_dir(updates.join("state.json"))?;
        let Err(error) = reset_update_state(&root) else {
            panic!("a directory at state.json must be reported");
        };
        assert!(error.contains("无法重置更新状态"), "{error}");
        Ok(())
    }
}
