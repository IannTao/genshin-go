//! Local, redacted file logging for the desktop launcher.
//!
//! Windows builds run as a GUI subsystem process, so stderr is not visible;
//! every record is appended to `<app data>/logs`. Development builds keep
//! writing to stderr as well. Files rotate daily and when one file reaches
//! [`LOG_FILE_LIMIT_BYTES`], and only the newest [`LOG_RETENTION`] files stay
//! on disk. Logs never leave this machine: there is no upload and no telemetry.

use genshin_go_core::local_db::AppDataDir;
use genshin_go_core::settings::{LauncherSettings, LogLevel};
use log::{LevelFilter, Log, Metadata, Record};
use regex::Regex;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, OnceLock},
};

/// Largest single log file before size rotation starts a new segment.
pub(crate) const LOG_FILE_LIMIT_BYTES: u64 = 4 * 1024 * 1024;
/// Number of newest log files kept under the log directory.
pub(crate) const LOG_RETENTION: usize = 7;

const LOG_PREFIX: &str = "genshin-go-";
const LOG_SUFFIX: &str = ".log";

static LOGGER: OnceLock<FileLogger> = OnceLock::new();

/// Initializes the process-wide file logger and returns the log directory.
///
/// A saved `settings.json` supplies the default level; `RUST_LOG` overrides it
/// for development runs. Initialization is best-effort: an unresolvable data
/// directory leaves a stderr-only logger instead of failing startup.
pub fn init() -> Option<PathBuf> {
    let app_data = AppDataDir::resolve_default().ok();
    let configured = app_data
        .as_ref()
        .and_then(|directory| read_configured_level(&directory.settings_path()))
        .unwrap_or_default();
    let level = std::env::var("RUST_LOG")
        .ok()
        .and_then(|value| level_from_rust_log(&value))
        .unwrap_or_else(|| level_filter(configured));
    let directory = app_data
        .as_ref()
        .map(AppDataDir::logs_dir)
        .filter(|directory| fs::create_dir_all(directory).is_ok());
    let logger = FileLogger::new(
        directory.clone(),
        LOG_FILE_LIMIT_BYTES,
        LOG_RETENTION,
        cfg!(debug_assertions),
    );
    if log::set_logger(LOGGER.get_or_init(|| logger)).is_ok() {
        log::set_max_level(level);
        log::info!(
            "Genshin-Go 启动；日志级别 {}；日志目录 {}",
            level,
            directory.as_deref().map_or_else(
                || "（不可用）".to_owned(),
                |path| path.display().to_string()
            )
        );
    }
    directory
}

/// Applies a player-selected level to the running process without a restart.
pub fn set_level(level: LogLevel) {
    log::set_max_level(level_filter(level));
}

/// Maps a saved preference to the global `log` filter.
pub(crate) const fn level_filter(level: LogLevel) -> LevelFilter {
    match level {
        LogLevel::Error => LevelFilter::Error,
        LogLevel::Warn => LevelFilter::Warn,
        LogLevel::Info => LevelFilter::Info,
        LogLevel::Debug => LevelFilter::Debug,
    }
}

fn read_configured_level(path: &Path) -> Option<LogLevel> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice::<LauncherSettings>(&bytes)
        .ok()
        .map(|settings| settings.logging.level)
}

fn level_from_rust_log(value: &str) -> Option<LevelFilter> {
    value
        .split(',')
        .filter_map(|directive| directive.rsplit('=').next())
        .find_map(|level| match level.trim().to_ascii_lowercase().as_str() {
            "off" => Some(LevelFilter::Off),
            "error" => Some(LevelFilter::Error),
            "warn" => Some(LevelFilter::Warn),
            "info" => Some(LevelFilter::Info),
            "debug" | "trace" => Some(LevelFilter::Debug),
            _ => None,
        })
}

struct FileLogger {
    directory: Option<PathBuf>,
    max_bytes: u64,
    retain: usize,
    stderr: bool,
    open: Mutex<Option<OpenLog>>,
}

struct OpenLog {
    file: File,
    date: String,
    segment: u32,
    size: u64,
}

impl FileLogger {
    fn new(directory: Option<PathBuf>, max_bytes: u64, retain: usize, stderr: bool) -> Self {
        Self {
            directory,
            max_bytes,
            retain,
            stderr,
            open: Mutex::new(None),
        }
    }

    fn write_record(&self, level: log::Level, target: &str, message: &str) {
        let line = redact_text(&format!("{} [{level}] {target}: {message}\n", timestamp()));
        if self.stderr {
            let _ = io::stderr().write_all(line.as_bytes());
        }
        let Some(directory) = self.directory.as_deref() else {
            return;
        };
        let Ok(mut open) = self.open.lock() else {
            return;
        };
        let bytes = u64::try_from(line.len()).unwrap_or(u64::MAX);
        let today = log_date();
        let needs_daily = open.as_ref().is_none_or(|current| current.date != today);
        if needs_daily {
            *open = None;
            let segment = latest_segment(directory, &today).unwrap_or(0);
            match self.open_segment(directory, &today, segment) {
                Some(log) => *open = Some(log),
                None => return,
            }
        }
        let rotate_for_size = open.as_ref().is_some_and(|current| {
            current.size > 0 && current.size.saturating_add(bytes) > self.max_bytes
        });
        if rotate_for_size {
            let next = open
                .as_ref()
                .map_or(1, |current| current.segment.saturating_add(1));
            if let Some(next_log) = self.open_segment(directory, &today, next) {
                *open = Some(next_log);
            }
        }
        let Some(current) = open.as_mut() else {
            return;
        };
        if current.file.write_all(line.as_bytes()).is_ok() {
            current.size = current.size.saturating_add(bytes);
        } else {
            *open = None;
        }
    }

    fn open_segment(&self, directory: &Path, date: &str, segment: u32) -> Option<OpenLog> {
        let path = log_path(directory, date, segment);
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()?;
        let size = file.metadata().map_or(0, |metadata| metadata.len());
        prune(directory, self.retain, &path);
        Some(OpenLog {
            file,
            date: date.to_owned(),
            segment,
            size,
        })
    }
}

impl Log for FileLogger {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        self.write_record(record.level(), record.target(), &record.args().to_string());
    }

    fn flush(&self) {}
}

fn log_path(directory: &Path, date: &str, segment: u32) -> PathBuf {
    if segment == 0 {
        directory.join(format!("{LOG_PREFIX}{date}{LOG_SUFFIX}"))
    } else {
        directory.join(format!("{LOG_PREFIX}{date}.{segment}{LOG_SUFFIX}"))
    }
}

fn timestamp() -> String {
    chrono::Local::now()
        .format("%Y-%m-%dT%H:%M:%S%.3f%:z")
        .to_string()
}

fn log_date() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn latest_segment(directory: &Path, date: &str) -> Option<u32> {
    fs::read_dir(directory)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let (file_date, segment) = log_key(name.to_str()?)?;
            (file_date == date).then_some(segment)
        })
        .max()
}

fn prune(directory: &Path, retain: usize, keep: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut files: Vec<((String, u32), PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            if path == keep {
                return None;
            }
            let name = path.file_name()?.to_str()?;
            let key = log_key(name)?;
            Some((key, path))
        })
        .collect();
    files.sort_by(|left, right| left.0.cmp(&right.0));
    let excess = files.len().saturating_sub(retain.saturating_sub(1));
    for (_, path) in files.into_iter().take(excess) {
        let _ = fs::remove_file(path);
    }
}

fn log_key(name: &str) -> Option<(String, u32)> {
    let rest = name.strip_prefix(LOG_PREFIX)?.strip_suffix(LOG_SUFFIX)?;
    let (date, segment) = if let Some((date, segment)) = rest.rsplit_once('.') {
        (date, segment.parse::<u32>().ok()?)
    } else {
        (rest, 0)
    };
    let mut parts = date.split('-');
    let year = parts.next()?;
    let month = parts.next()?;
    let day = parts.next()?;
    if parts.next().is_some()
        || year.len() != 4
        || month.len() != 2
        || day.len() != 2
        || !year.chars().all(|c| c.is_ascii_digit())
        || !month.chars().all(|c| c.is_ascii_digit())
        || !day.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some((date.to_owned(), segment))
}

/// Applies every redaction rule to `text`, preserving line breaks.
pub(crate) fn redact_text(text: &str) -> String {
    text.split_inclusive('\n')
        .map(redact_line)
        .collect::<String>()
}

fn redact_line(line: &str) -> String {
    static RULES: LazyLock<RedactionRules> = LazyLock::new(RedactionRules::compile);
    let mut output = line.to_owned();
    for (pattern, replacement) in RULES.as_slice() {
        output = pattern.replace_all(&output, *replacement).into_owned();
    }
    output
}

struct RedactionRules {
    rules: Vec<(Regex, &'static str)>,
}

impl RedactionRules {
    fn compile() -> Self {
        let definitions: [(&str, &str); 10] = [
            (
                r"(?i)\b(cookie|set-cookie|authorization|proxy-authorization)\s*:\s*[^\r\n]*",
                "$1: [REDACTED]",
            ),
            (
                r#"(?i)"(authorization|cookie|set-cookie|proxy-authorization)"\s*:\s*"(?:[^"\\]|\\.)*""#,
                r#""$1":"[REDACTED]""#,
            ),
            (
                r#"(?i)"(stoken|cookie_token|ltoken|ltuid|account_id|cookie_header|community_cookie)"\s*:\s*"(?:[^"\\]|\\.)*""#,
                r#""$1":"[REDACTED]""#,
            ),
            (
                r#"(?i)\b(stoken|cookie_token|ltoken|ltuid|account_id|cookie_header|community_cookie)\s*[=:]\s*"?[^&;,\s"]*"?"#,
                "$1=[REDACTED]",
            ),
            (r"(?i)\bBearer\s+[A-Za-z0-9._~+/\-]+=*", "Bearer [REDACTED]"),
            (
                r"(?i)\b((?:https?|socks5h?|socks4)://)[^/\s@]+@",
                "$1[REDACTED]@",
            ),
            (
                r#"(?i)((?:代理地址|代理服务器|proxy(?:_url|_address)?)\s*[:=：]\s*)(?:"[^"]*"|[^\s,;)]+)"#,
                "$1[REDACTED]",
            ),
            (r"(?:\d{1,3}\.){3}\d{1,3}:\d{1,5}", "[ADDRESS]"),
            (r"\[[0-9A-Fa-f:]+\]:\d{1,5}", "[ADDRESS]"),
            (r"\b\d{9,10}\b", "[UID]"),
        ];
        Self {
            rules: definitions
                .into_iter()
                .filter_map(|(pattern, replacement)| {
                    Regex::new(pattern).ok().map(|regex| (regex, replacement))
                })
                .collect(),
        }
    }

    fn as_slice(&self) -> &[(Regex, &'static str)] {
        &self.rules
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Read as _,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn sandbox(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/t01-fixtures")
            .join(format!("logging-{name}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&path)?;
        Ok(path)
    }

    fn read_dir_names(directory: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(directory).map_or_default(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
                .collect()
        });
        names.sort();
        names
    }

    #[test]
    fn sensitive_fields_are_redacted_from_log_lines() {
        let line = concat!(
            "2026-12-12T00:00:00.000Z [INFO] genshin: ",
            "Cookie: account_id=100000001; cookie_token=SECRETCOOKIE; ltoken=SECRETLT; ltuid=SECRETLTUID\n",
            "2026-12-12T00:00:01.000Z [INFO] genshin: ",
            "stoken=SECRETSTOKEN Authorization: Bearer SECRETBEARER\n",
            "2026-12-12T00:00:02.000Z [INFO] genshin: ",
            "proxy=http://alice:password@10.1.2.3:8080 代理地址：10.9.8.7:7890 连接 10.5.5.5:1234\n",
            "2026-12-12T00:00:03.000Z [INFO] genshin: 完整 UID 123456789\n",
            "2026-12-12T00:00:03.500Z [INFO] genshin: 十位 UID 1234567890\n",
            r#"2026-12-12T00:00:04.000Z [INFO] genshin: {"cookie_token":"JSONSECRET","authorization":"Bearer JSONBEARER"}"#
        );
        let redacted = redact_text(line);
        for secret in [
            "SECRETCOOKIE",
            "SECRETLT",
            "SECRETLTUID",
            "SECRETSTOKEN",
            "SECRETBEARER",
            "alice:password",
            "10.1.2.3:8080",
            "10.9.8.7:7890",
            "123456789",
            "1234567890",
            "JSONSECRET",
            "JSONBEARER",
        ] {
            assert!(
                !redacted.contains(secret),
                "secret leaked: {secret} in {redacted}"
            );
        }
        assert!(redacted.contains("[REDACTED]"), "{redacted}");
        assert!(redacted.contains("[ADDRESS]"), "{redacted}");
        assert!(redacted.contains("[UID]"), "{redacted}");
    }

    #[test]
    fn tip_text_and_log_structure_survive_redaction() {
        let text = "第一条 [INFO] 无敏感字段\n第二条 UID 987654321\n";
        let redacted = redact_text(text);
        assert!(redacted.contains("第一条 [INFO] 无敏感字段\n"));
        assert!(redacted.contains("[UID]"));
        assert!(!redacted.contains("987654321"));
    }

    #[test]
    fn levels_map_to_the_global_log_filter() {
        assert_eq!(level_filter(LogLevel::Error), LevelFilter::Error);
        assert_eq!(level_filter(LogLevel::Warn), LevelFilter::Warn);
        assert_eq!(level_filter(LogLevel::Info), LevelFilter::Info);
        assert_eq!(level_filter(LogLevel::Debug), LevelFilter::Debug);
        assert_eq!(level_from_rust_log("warn"), Some(LevelFilter::Warn));
        assert_eq!(
            level_from_rust_log("genshin_go=debug,info"),
            Some(LevelFilter::Debug)
        );
        assert_eq!(
            level_from_rust_log("genshin_go_workbench=debug"),
            Some(LevelFilter::Debug)
        );
        assert_eq!(level_from_rust_log("off"), Some(LevelFilter::Off));
    }

    #[test]
    fn log_files_rotate_by_size_and_keep_the_newest_entries()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = sandbox("rotate")?;
        let logger = FileLogger::new(Some(directory.clone()), 256, 3, false);
        for index in 0..40 {
            logger.write_record(log::Level::Info, "test", &format!("事件 {index}"));
        }
        let names = read_dir_names(&directory);
        assert!(!names.is_empty(), "logs must be written to disk");
        assert!(
            names.len() <= 3,
            "retention keeps at most three files: {names:?}"
        );
        assert!(
            names.iter().all(|name| log_key(name).is_some()),
            "{names:?}"
        );

        let newest = names.last().ok_or("missing log file")?;
        let mut contents = String::new();
        File::open(directory.join(newest))?.read_to_string(&mut contents)?;
        assert!(
            contents.contains("事件 39"),
            "newest file keeps the last record: {contents}"
        );
        for name in &names {
            let mut contents = String::new();
            File::open(directory.join(name))?.read_to_string(&mut contents)?;
            assert!(contents.contains("[INFO] test:"), "{name}: {contents}");
        }
        Ok(())
    }

    #[test]
    fn a_restart_appends_to_the_latest_segment() -> Result<(), Box<dyn std::error::Error>> {
        let directory = sandbox("restart")?;
        let date = log_date();
        fs::write(
            directory.join(format!("genshin-go-{date}.log")),
            b"older base record\n",
        )?;
        fs::write(
            directory.join(format!("genshin-go-{date}.2.log")),
            b"older segment record\n",
        )?;
        let logger = FileLogger::new(Some(directory.clone()), 1_000_000, 7, false);
        logger.write_record(log::Level::Info, "test", "重启后的记录");

        let segment = fs::read_to_string(directory.join(format!("genshin-go-{date}.2.log")))?;
        assert!(segment.contains("重启后的记录"), "{segment}");
        let base = fs::read_to_string(directory.join(format!("genshin-go-{date}.log")))?;
        assert!(!base.contains("重启后的记录"), "{base}");
        Ok(())
    }

    #[test]
    fn log_names_order_by_date_then_segment() {
        let mut keys = [
            log_key("genshin-go-2026-12-12.2.log"),
            log_key("genshin-go-2026-12-11.log"),
            log_key("genshin-go-2026-12-12.log"),
            log_key("genshin-go-2026-12-12.1.log"),
        ];
        keys.sort();
        let ordered: Vec<Option<(String, u32)>> = keys.to_vec();
        assert_eq!(
            ordered,
            vec![
                Some(("2026-12-11".into(), 0)),
                Some(("2026-12-12".into(), 0)),
                Some(("2026-12-12".into(), 1)),
                Some(("2026-12-12".into(), 2)),
            ]
        );
        assert_eq!(log_key("other.txt"), None);
    }

    #[test]
    fn a_missing_log_directory_does_not_panic() {
        let logger = FileLogger::new(None, 256, 3, false);
        logger.write_record(log::Level::Error, "test", "没有日志目录");
    }
}
