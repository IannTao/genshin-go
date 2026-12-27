//! Most recent startup plugin load log and skipped invalid directories.

use crate::local_db::LocalDb;
#[cfg(target_os = "windows")]
use crate::local_db::{DbError, WriteTx};
use serde::{Deserialize, Serialize};

/// One plugin entry that took part in the latest startup load plan.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLoadEntry {
    /// One-based loading order; the built-in agent stays first when enabled.
    pub order: u32,
    /// Plugin directory name under the plugins root.
    pub dir_name: String,
    /// Player-facing plugin name.
    pub name: String,
    /// Declared plugin version, when available.
    pub version: Option<String>,
    /// Entry DLL file name relative to the plugin directory.
    pub entry_file: String,
    /// Source key: `builtin`, `catalog`, `url` or `local`.
    pub source: String,
    /// Whether this entry is the first-party built-in agent.
    pub builtin: bool,
}

/// One invalid directory skipped while scanning the plugins root.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedPluginDir {
    /// Invalid directory name under the plugins root.
    pub dir_name: String,
    /// Concise player-facing reason the directory was skipped.
    pub reason: String,
}

/// Complete latest-launch load log projected to the plugin inspector.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLoadLog {
    /// Local timestamp in `YYYY-MM-DD HH:mm` form.
    pub recorded_at: String,
    /// Ordered load entries; empty when injection was disabled at launch.
    pub entries: Vec<PluginLoadEntry>,
    /// Invalid directories skipped during the same startup scan.
    pub skipped: Vec<SkippedPluginDir>,
}

/// Loads the persisted latest startup load log, if any.
#[cfg(target_os = "windows")]
pub fn load_log(db: &LocalDb) -> Result<Option<PluginLoadLog>, String> {
    let raw = db.read(|tx| {
        tx.query_optional(
            "SELECT log_json FROM plugin_load_log WHERE singleton = 1",
            [],
            |row| row.get::<_, String>(0),
        )
    })?;
    let Some(raw) = raw else {
        return Ok(None);
    };
    serde_json::from_str(&raw)
        .map(Some)
        .map_err(|error| format!("读取插件加载日志失败：{error}"))
}

/// Loads the persisted latest startup load log, if any.
#[cfg(not(target_os = "windows"))]
pub fn load_log(_db: &LocalDb) -> Result<Option<PluginLoadLog>, String> {
    Ok(None)
}

/// Replaces the persisted latest startup load log.
#[cfg(target_os = "windows")]
pub fn save_log(db: &LocalDb, log: &PluginLoadLog) -> Result<(), String> {
    let raw =
        serde_json::to_string(log).map_err(|error| format!("保存插件加载日志失败：{error}"))?;
    db.write(|tx| write_log(tx, &raw))
}

/// Replaces the persisted latest startup load log.
#[cfg(not(target_os = "windows"))]
pub fn save_log(_db: &LocalDb, _log: &PluginLoadLog) -> Result<(), String> {
    Err("本期仅支持 Windows 保存插件加载日志".into())
}

#[cfg(target_os = "windows")]
fn write_log(tx: &WriteTx<'_>, raw: &str) -> Result<(), DbError> {
    tx.execute(
        "INSERT INTO plugin_load_log (singleton, log_json) VALUES (1, ?1)
         ON CONFLICT(singleton) DO UPDATE SET log_json = excluded.log_json",
        [raw],
    )?;
    Ok(())
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use crate::local_db::TempDb;

    #[test]
    fn persists_and_reloads_the_latest_load_log() -> Result<(), String> {
        let temp = TempDb::open("plugin-load-log")?;
        assert!(load_log(&temp)?.is_none());

        let log = PluginLoadLog {
            recorded_at: "2026-12-27 19:08".into(),
            entries: vec![PluginLoadEntry {
                order: 1,
                dir_name: "GenshinGoAgent".into(),
                name: "游戏内代理（圣遗物穿戴）".into(),
                version: Some("1.0.0".into()),
                entry_file: "GenshinGoAgent.dll".into(),
                source: "builtin".into(),
                builtin: true,
            }],
            skipped: vec![SkippedPluginDir {
                dir_name: "MissingIni".into(),
                reason: "缺少 config.ini".into(),
            }],
        };
        save_log(&temp, &log)?;
        assert_eq!(load_log(&temp)?, Some(log.clone()));

        let replacement = PluginLoadLog {
            recorded_at: "2026-12-27 20:00".into(),
            entries: Vec::new(),
            skipped: Vec::new(),
        };
        save_log(&temp, &replacement)?;
        assert_eq!(load_log(&temp)?, Some(replacement));
        Ok(())
    }
}
