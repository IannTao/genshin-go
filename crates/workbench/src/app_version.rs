//! Resolves the version shown on the About page.
//!
//! A packaged NSH application ships its manifest as `nsh/app.json` next to the
//! executable; `nsh run` has no packaged manifest, so development builds fall
//! back to the crate version compiled into the binary.

use std::path::{Path, PathBuf};

/// Returns the packaged application version, or the crate version in development.
pub(crate) fn version() -> String {
    version_or(candidate_paths())
}

fn version_or(paths: impl IntoIterator<Item = PathBuf>) -> String {
    paths
        .into_iter()
        .find_map(|path| version_from(&path))
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned())
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(directory) = std::env::var_os("NSH_APP_DIR") {
        let directory = PathBuf::from(directory);
        paths.push(directory.join("app.json"));
        paths.push(directory.join("nsh").join("app.json"));
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        paths.push(directory.join("nsh").join("app.json"));
    }
    paths
}

fn version_from(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value
        .get("version")?
        .as_str()
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn sandbox(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/t01-fixtures")
            .join(format!(
                "app-version-{name}-{}-{unique}",
                std::process::id()
            ));
        fs::create_dir_all(&path)?;
        Ok(path)
    }

    #[test]
    fn reads_the_version_from_a_packaged_manifest() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("manifest")?;
        let manifest = root.join("app.json");
        fs::write(
            &manifest,
            br#"{"name":"Genshin-Go","version":"1.0.0","build":1}"#,
        )?;
        assert_eq!(version_from(&manifest).as_deref(), Some("1.0.0"));
        Ok(())
    }

    #[test]
    fn reads_unified_date_version_from_a_packaged_manifest()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("date-manifest")?;
        let manifest = root.join("app.json");
        fs::write(
            &manifest,
            br#"{"name":"Genshin-Go","version":"1.1.0-20261223.1","build":2}"#,
        )?;
        assert_eq!(version_from(&manifest).as_deref(), Some("1.1.0-20261223.1"));
        Ok(())
    }

    #[test]
    fn missing_or_invalid_manifests_fall_back_without_a_version()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("fallback")?;
        assert_eq!(version_from(&root.join("missing.json")), None);

        let invalid = root.join("invalid.json");
        fs::write(&invalid, b"{ not json")?;
        assert_eq!(version_from(&invalid), None);

        let blank = root.join("blank.json");
        fs::write(&blank, br#"{"version":"   "}"#)?;
        assert_eq!(version_from(&blank), None);

        let numeric = root.join("numeric.json");
        fs::write(&numeric, br#"{"version":100}"#)?;
        assert_eq!(version_from(&numeric), None);
        Ok(())
    }

    #[test]
    fn the_crate_version_is_the_development_fallback() {
        assert_eq!(
            version_or(std::iter::empty()),
            env!("CARGO_PKG_VERSION").to_owned()
        );
        assert_eq!(
            version_or([root_less_path()]),
            env!("CARGO_PKG_VERSION").to_owned()
        );
    }

    fn root_less_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/t01-fixtures/missing-app-version.json")
    }
}
