//! Resolves the built-in agent binary from the launcher installation directory.
//!
//! The agent is distributed next to the launcher and is injected from
//! `<install>/GenshinGoAgent/GenshinGoAgent.dll`. Resolution never consults the
//! user-writable `Plugins` directory, never downloads anything, and rejects
//! reparse points so a same-name file elsewhere cannot be substituted.

use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{BUILTIN_AGENT_DIR, BUILTIN_AGENT_FILE};

/// Directory of the running launcher executable.
pub(crate) fn launcher_install_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|error| format!("无法获取启动器路径：{error}"))?;
    exe.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "启动器路径缺少安装目录".to_owned())
}

/// Resolves the built-in agent DLL under one launcher installation directory.
pub(crate) fn resolve_builtin_agent_dll(install_dir: &Path) -> Result<PathBuf, String> {
    let install = install_dir
        .canonicalize()
        .map_err(|error| format!("无法解析启动器安装目录：{error}"))?;
    let agent_dir = install.join(BUILTIN_AGENT_DIR);
    let directory_metadata =
        fs::symlink_metadata(&agent_dir).map_err(|error| format!("未找到内置代理目录：{error}"))?;
    if !directory_metadata.is_dir() || is_reparse_point(&directory_metadata) {
        return Err("内置代理目录不是普通文件夹".to_owned());
    }
    let candidate = agent_dir.join(BUILTIN_AGENT_FILE);
    let metadata = fs::symlink_metadata(&candidate)
        .map_err(|error| format!("未找到内置代理二进制：{error}"))?;
    if !metadata.is_file() || is_reparse_point(&metadata) {
        return Err("内置代理二进制不是普通文件".to_owned());
    }
    let resolved = candidate
        .canonicalize()
        .map_err(|error| format!("无法解析内置代理路径：{error}"))?;
    let expected_parent = agent_dir
        .canonicalize()
        .map_err(|error| format!("无法解析内置代理目录：{error}"))?;
    if resolved.parent() != Some(expected_parent.as_path())
        || !resolved.starts_with(&install)
        || !resolved
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(BUILTIN_AGENT_FILE))
    {
        return Err("内置代理路径越出启动器安装目录".to_owned());
    }
    Ok(resolved)
}

#[cfg(target_os = "windows")]
fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    metadata.file_attributes() & 0x0400 != 0
}

#[cfg(not(target_os = "windows"))]
fn is_reparse_point(_metadata: &fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "genshin-go-agent-path-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap_or_else(|error| panic!("创建临时目录失败：{error}"));
        directory
    }

    fn write_agent(root: &Path, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = root.join(relative);
        let parent = path.parent().unwrap_or_else(|| panic!("缺少父目录"));
        fs::create_dir_all(parent).unwrap_or_else(|error| panic!("创建目录失败：{error}"));
        fs::write(&path, bytes).unwrap_or_else(|error| panic!("写入代理失败：{error}"));
        path
    }

    #[test]
    fn resolves_only_the_install_directory_agent() {
        let root = workspace("install");
        let agent = write_agent(
            &root,
            &format!(r"{BUILTIN_AGENT_DIR}\{BUILTIN_AGENT_FILE}"),
            b"official-agent",
        );
        let resolved = resolve_builtin_agent_dll(&root)
            .unwrap_or_else(|error| panic!("解析内置代理失败：{error}"));
        assert_eq!(
            fs::read(&resolved).unwrap_or_else(|error| panic!("读取失败：{error}")),
            b"official-agent"
        );
        assert_eq!(resolved, agent.canonicalize().unwrap_or(agent));
    }

    #[test]
    fn ignores_a_same_name_file_in_user_plugins() {
        let root = workspace("plugins");
        write_agent(
            &root,
            &format!(r"{BUILTIN_AGENT_DIR}\{BUILTIN_AGENT_FILE}"),
            b"official-agent",
        );
        write_agent(
            &root,
            &format!(r"Plugins\{BUILTIN_AGENT_DIR}\{BUILTIN_AGENT_FILE}"),
            b"user-agent",
        );
        let resolved = resolve_builtin_agent_dll(&root)
            .unwrap_or_else(|error| panic!("解析内置代理失败：{error}"));
        assert_eq!(
            fs::read(&resolved).unwrap_or_else(|error| panic!("读取失败：{error}")),
            b"official-agent"
        );
    }

    #[test]
    fn rejects_missing_or_invalid_agent_entries() {
        let root = workspace("missing");
        assert!(resolve_builtin_agent_dll(&root).is_err());

        let directory = write_agent(
            &root,
            &format!(r"{BUILTIN_AGENT_DIR}\{BUILTIN_AGENT_FILE}"),
            b"placeholder",
        );
        fs::remove_file(&directory).unwrap_or_else(|error| panic!("删除文件失败：{error}"));
        fs::create_dir_all(&directory).unwrap_or_else(|error| panic!("创建目录失败：{error}"));
        assert!(resolve_builtin_agent_dll(&root).is_err());
    }
}
