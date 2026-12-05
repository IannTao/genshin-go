//! Plugin injection switches stored in the local SQLite database.

use crate::local_db::LocalDb;
#[cfg(target_os = "windows")]
use crate::local_db::{DbError, ReadTx, WriteTx};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

/// Schema for plugin injection switches, introduced by migration v14.
pub(crate) const SCHEMA: &str = "
    CREATE TABLE plugin_injection (
        singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
        injection_enabled INTEGER NOT NULL CHECK (injection_enabled IN (0, 1)),
        legacy_imported INTEGER NOT NULL CHECK (legacy_imported IN (0, 1))
    );
    INSERT INTO plugin_injection (singleton, injection_enabled, legacy_imported)
    VALUES (1, 0, 0);
    CREATE TABLE plugin_toggles (
        dir_name TEXT NOT NULL PRIMARY KEY,
        enabled INTEGER NOT NULL CHECK (enabled IN (0, 1))
    );
";

/// Injection master switch and explicit per-plugin overrides.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PluginState {
    pub(super) injection_enabled: bool,
    plugins: BTreeMap<String, bool>,
}

impl PluginState {
    /// Reports whether a plugin is enabled, defaulting new plugins to on.
    pub(super) fn is_plugin_enabled(&self, dir_name: &str) -> bool {
        self.plugins
            .get(dir_name)
            .or_else(|| {
                self.plugins
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(dir_name))
                    .map(|(_, enabled)| enabled)
            })
            .copied()
            .unwrap_or(true)
    }

    /// Stores one explicit per-plugin override.
    pub(super) fn set_plugin_enabled(&mut self, dir_name: &str, enabled: bool) {
        let key = self
            .find_plugin_key(dir_name)
            .unwrap_or_else(|| dir_name.to_owned());
        self.plugins.insert(key, enabled);
    }

    fn find_plugin_key(&self, dir_name: &str) -> Option<String> {
        if self.plugins.contains_key(dir_name) {
            return Some(dir_name.to_owned());
        }
        self.plugins
            .keys()
            .find(|key| key.eq_ignore_ascii_case(dir_name))
            .cloned()
    }

    pub(super) fn remove_plugin(&mut self, dir_name: &str) {
        self.plugins
            .retain(|key, _| !key.eq_ignore_ascii_case(dir_name));
    }
}

#[cfg(target_os = "windows")]
impl PluginState {
    /// Loads the switches, importing a legacy `plugins-state.json` exactly once.
    pub(super) fn load(db: &LocalDb, legacy_path: &Path) -> Result<Self, String> {
        let (state, imported) = db.read(|tx| {
            let (injection_enabled, imported) = read_header(tx)?;
            Ok((read_state(tx, injection_enabled)?, imported))
        })?;
        if imported {
            return Ok(state);
        }
        let legacy = read_legacy(legacy_path)?;
        let state = db.write(|tx| {
            let (injection_enabled, imported) = read_header(tx)?;
            if imported {
                return read_state(tx, injection_enabled);
            }
            let state = legacy.unwrap_or_default();
            write_state(tx, &state, true)?;
            Ok(state)
        })?;
        if legacy_path.is_file() {
            let migrated = legacy_path.with_extension("json.migrated");
            let _ = std::fs::rename(legacy_path, migrated);
        }
        Ok(state)
    }

    /// Replaces the master switch and all explicit per-plugin overrides.
    pub(super) fn save(&self, db: &LocalDb) -> Result<(), String> {
        db.write(|tx| write_state(tx, self, true))
    }
}

#[cfg(not(target_os = "windows"))]
impl PluginState {
    pub(super) fn load(_db: &LocalDb, _legacy_path: &Path) -> Result<Self, String> {
        Err("本期仅支持 Windows 管理插件状态".into())
    }

    pub(super) fn save(&self, _db: &LocalDb) -> Result<(), String> {
        Err("本期仅支持 Windows 保存插件状态".into())
    }
}

#[cfg(target_os = "windows")]
fn read_header(tx: &ReadTx<'_>) -> Result<(bool, bool), DbError> {
    tx.query_row(
        "SELECT injection_enabled, legacy_imported
         FROM plugin_injection WHERE singleton = 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

#[cfg(target_os = "windows")]
fn read_state(tx: &ReadTx<'_>, injection_enabled: bool) -> Result<PluginState, DbError> {
    let plugins = tx.query_try_collect(
        "SELECT dir_name, enabled FROM plugin_toggles",
        [],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
        |(dir_name, enabled)| Ok((dir_name, enabled)),
    )?;
    Ok(PluginState {
        injection_enabled,
        plugins,
    })
}

#[cfg(target_os = "windows")]
fn write_state(
    tx: &WriteTx<'_>,
    state: &PluginState,
    legacy_imported: bool,
) -> Result<(), DbError> {
    tx.execute(
        "INSERT INTO plugin_injection (singleton, injection_enabled, legacy_imported)
         VALUES (1, ?1, ?2)
         ON CONFLICT(singleton) DO UPDATE SET
             injection_enabled = excluded.injection_enabled,
             legacy_imported = excluded.legacy_imported",
        rusqlite::params![state.injection_enabled, legacy_imported],
    )?;
    tx.execute("DELETE FROM plugin_toggles", [])?;
    let mut insert =
        tx.prepare("INSERT INTO plugin_toggles (dir_name, enabled) VALUES (?1, ?2)")?;
    for (dir_name, enabled) in &state.plugins {
        insert.execute(rusqlite::params![dir_name, enabled])?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn read_legacy(path: &Path) -> Result<Option<PluginState>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("读取插件状态失败：{error}")),
    };
    let legacy: LegacyState =
        serde_json::from_slice(&bytes).map_err(|error| format!("插件状态文件损坏：{error}"))?;
    if legacy.version != 1 {
        return Err(format!("不支持的插件状态版本：{}", legacy.version));
    }
    Ok(Some(PluginState {
        injection_enabled: legacy.injection_enabled,
        plugins: legacy.plugins,
    }))
}

#[cfg(target_os = "windows")]
#[derive(Deserialize)]
struct LegacyState {
    version: u32,
    #[serde(default)]
    injection_enabled: bool,
    #[serde(default)]
    plugins: BTreeMap<String, bool>,
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use crate::local_db::TempDb;

    #[test]
    fn defaults_off_and_enables_new_plugins() -> Result<(), String> {
        let temp = TempDb::open("plugin-state-default")?;
        let state = PluginState::load(&temp, &temp.app_data().legacy_plugin_state_path())?;
        assert!(!state.injection_enabled);
        assert!(state.is_plugin_enabled("alpha"));
        assert!(state.is_plugin_enabled("ALPHA"));
        Ok(())
    }

    #[test]
    fn persists_toggles_and_clears_removed_plugins() -> Result<(), String> {
        let temp = TempDb::open("plugin-state-persist")?;
        let legacy = temp.app_data().legacy_plugin_state_path();
        let mut state = PluginState::load(&temp, &legacy)?;
        state.injection_enabled = true;
        state.set_plugin_enabled("alpha", false);
        state.set_plugin_enabled("beta", true);
        state.save(&temp)?;

        let reloaded = PluginState::load(&temp, &legacy)?;
        assert!(reloaded.injection_enabled);
        assert!(!reloaded.is_plugin_enabled("alpha"));
        assert!(!reloaded.is_plugin_enabled("ALPHA"));
        assert!(reloaded.is_plugin_enabled("beta"));
        assert!(reloaded.is_plugin_enabled("gamma"));

        let mut updated = reloaded;
        updated.remove_plugin("alpha");
        updated.save(&temp)?;
        assert!(PluginState::load(&temp, &legacy)?.is_plugin_enabled("alpha"));
        Ok(())
    }

    #[test]
    fn keeps_the_builtin_agent_toggle_isolated_from_other_plugins() -> Result<(), String> {
        let temp = TempDb::open("plugin-state-builtin-agent")?;
        let legacy = temp.app_data().legacy_plugin_state_path();
        let mut state = PluginState::load(&temp, &legacy)?;
        state.injection_enabled = true;
        state.set_plugin_enabled(crate::game_proxy::BUILTIN_AGENT_DIR, false);
        state.set_plugin_enabled("alpha", true);
        state.save(&temp)?;

        let reloaded = PluginState::load(&temp, &legacy)?;
        assert!(reloaded.injection_enabled);
        assert!(!reloaded.is_plugin_enabled(crate::game_proxy::BUILTIN_AGENT_DIR));
        assert!(reloaded.is_plugin_enabled("alpha"));
        Ok(())
    }

    #[test]
    fn imports_legacy_json_once_and_renames_the_file() -> Result<(), String> {
        let temp = TempDb::open("plugin-state-legacy")?;
        let legacy = temp.app_data().legacy_plugin_state_path();
        std::fs::write(
            &legacy,
            br#"{"version":1,"injection_enabled":true,"plugins":{"alpha":false}}"#,
        )
        .map_err(|error| error.to_string())?;

        let state = PluginState::load(&temp, &legacy)?;
        assert!(state.injection_enabled);
        assert!(!state.is_plugin_enabled("alpha"));
        assert!(!legacy.exists());
        assert!(legacy.with_extension("json.migrated").is_file());

        let reloaded = PluginState::load(&temp, &legacy)?;
        assert!(reloaded.injection_enabled);
        assert!(!reloaded.is_plugin_enabled("alpha"));
        Ok(())
    }

    #[test]
    fn corrupt_legacy_json_surfaces_an_error_without_marking_imported() -> Result<(), String> {
        let temp = TempDb::open("plugin-state-corrupt")?;
        let legacy = temp.app_data().legacy_plugin_state_path();
        std::fs::write(&legacy, b"{broken").map_err(|error| error.to_string())?;

        let Err(error) = PluginState::load(&temp, &legacy) else {
            return Err("corrupt legacy state must be rejected".into());
        };
        assert!(error.contains("插件状态文件损坏"), "error: {error}");
        assert!(legacy.is_file());
        Ok(())
    }
}
