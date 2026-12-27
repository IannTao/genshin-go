//! Persisted acquisition source for installed game plugins.

use crate::local_db::LocalDb;
#[cfg(target_os = "windows")]
use crate::local_db::{DbError, WriteTx};
use std::collections::BTreeMap;

/// Source an installed plugin archive came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginInstallSource {
    /// Preset plugin repository in the acquisition dialog.
    Catalog,
    /// External `http(s)` direct link.
    Url,
    /// Local ZIP archive or existing directory under the plugins root.
    Local,
}

impl PluginInstallSource {
    /// Stable key persisted in SQLite and projected to TSX.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Catalog => "catalog",
            Self::Url => "url",
            Self::Local => "local",
        }
    }

    /// Restores a persisted or projected key, defaulting unknown values to local.
    #[must_use]
    pub fn from_key(value: &str) -> Self {
        match value {
            "catalog" => Self::Catalog,
            "url" => Self::Url,
            _ => Self::Local,
        }
    }
}

/// Loads every persisted plugin source keyed by directory name.
#[cfg(target_os = "windows")]
pub fn load_sources(db: &LocalDb) -> Result<BTreeMap<String, String>, String> {
    let rows = db.read(|tx| {
        tx.query_vec(
            "SELECT dir_name, source FROM plugin_sources ORDER BY dir_name",
            [],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
    })?;
    Ok(rows
        .into_iter()
        .map(|(dir_name, source)| {
            (
                dir_name,
                PluginInstallSource::from_key(&source).key().to_owned(),
            )
        })
        .collect())
}

/// Loads every persisted plugin source keyed by directory name.
#[cfg(not(target_os = "windows"))]
pub fn load_sources(_db: &LocalDb) -> Result<BTreeMap<String, String>, String> {
    Ok(BTreeMap::new())
}

/// Persists the acquisition source of one installed plugin.
#[cfg(target_os = "windows")]
pub fn set_plugin_source(
    db: &LocalDb,
    dir_name: &str,
    source: PluginInstallSource,
) -> Result<(), String> {
    db.write(|tx| write_source(tx, dir_name, source))
}

/// Persists the acquisition source of one installed plugin.
#[cfg(not(target_os = "windows"))]
pub fn set_plugin_source(
    _db: &LocalDb,
    _dir_name: &str,
    _source: PluginInstallSource,
) -> Result<(), String> {
    Err("本期仅支持 Windows 记录插件安装来源".into())
}

/// Removes the persisted source when one plugin is deleted.
#[cfg(target_os = "windows")]
pub fn remove_plugin_source(db: &LocalDb, dir_name: &str) -> Result<(), String> {
    db.write(|tx| {
        tx.execute(
            "DELETE FROM plugin_sources WHERE dir_name = ?1 COLLATE NOCASE",
            [dir_name],
        )?;
        Ok(())
    })
}

/// Removes the persisted source when one plugin is deleted.
#[cfg(not(target_os = "windows"))]
pub fn remove_plugin_source(_db: &LocalDb, _dir_name: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
fn write_source(
    tx: &WriteTx<'_>,
    dir_name: &str,
    source: PluginInstallSource,
) -> Result<(), DbError> {
    tx.execute(
        "INSERT INTO plugin_sources (dir_name, source) VALUES (?1, ?2)
         ON CONFLICT(dir_name) DO UPDATE SET source = excluded.source",
        rusqlite::params![dir_name, source.key()],
    )?;
    Ok(())
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use crate::local_db::TempDb;

    #[test]
    fn persists_updates_and_removes_plugin_sources() -> Result<(), String> {
        let temp = TempDb::open("plugin-sources")?;
        assert!(load_sources(&temp)?.is_empty());

        set_plugin_source(&temp, "AlphaTool", PluginInstallSource::Catalog)?;
        set_plugin_source(&temp, "WrappedTool", PluginInstallSource::Local)?;
        let loaded = load_sources(&temp)?;
        assert_eq!(loaded.get("AlphaTool").map(String::as_str), Some("catalog"));
        assert_eq!(loaded.get("WrappedTool").map(String::as_str), Some("local"));

        set_plugin_source(&temp, "AlphaTool", PluginInstallSource::Url)?;
        assert_eq!(
            load_sources(&temp)?.get("AlphaTool").map(String::as_str),
            Some("url")
        );
        remove_plugin_source(&temp, "alphatool")?;
        assert!(!load_sources(&temp)?.contains_key("AlphaTool"));
        assert_eq!(
            load_sources(&temp)?.get("WrappedTool").map(String::as_str),
            Some("local")
        );
        Ok(())
    }

    #[test]
    fn maps_source_keys_and_defaults_to_local() {
        for (key, source) in [
            ("catalog", PluginInstallSource::Catalog),
            ("url", PluginInstallSource::Url),
            ("local", PluginInstallSource::Local),
            ("unknown", PluginInstallSource::Local),
        ] {
            assert_eq!(PluginInstallSource::from_key(key), source);
            assert_eq!(source.key(), if key == "unknown" { "local" } else { key });
        }
    }
}
