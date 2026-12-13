//! Player-facing, redacted descriptions for common failure types.
//!
//! Error values often carry file paths, parser positions, HTTP status text, or
//! storage-engine messages that must never reach the player. These helpers log
//! the original error for diagnostics and return copy that states what the
//! player can do next.

use genshin_data::error::DataError;
use std::io::ErrorKind;

/// Describes an I/O failure without exposing paths or operating-system codes.
pub fn io(error: &std::io::Error) -> &'static str {
    log::warn!("文件操作失败：{error}");
    match error.kind() {
        ErrorKind::NotFound => "找不到所需文件，可能已被移动或删除。",
        ErrorKind::PermissionDenied => "没有权限访问该文件或目录，请检查系统权限后重试。",
        ErrorKind::AlreadyExists => "目标文件已存在，请更换名称或位置后重试。",
        ErrorKind::StorageFull => "磁盘空间不足，请清理空间后重试。",
        ErrorKind::ReadOnlyFilesystem => "目标位置不可写入，请更换可写目录后重试。",
        ErrorKind::TimedOut => "文件操作超时，请稍后重试。",
        ErrorKind::Interrupted => "文件操作被中断，请重试。",
        ErrorKind::InvalidData => "文件内容无法识别，请重新获取后再试。",
        _ => "文件读写失败，请稍后重试。",
    }
}

/// Describes a JSON parsing failure without exposing parser internals.
pub fn json(error: &serde_json::Error) -> &'static str {
    log::warn!("JSON 解析失败：{error}");
    "数据文件内容损坏或格式不正确，请重新获取后再试。"
}

/// Describes a game-data document failure without exposing internal keys.
pub fn data(error: &DataError) -> &'static str {
    log::warn!("游戏资料解析失败：{error}");
    match error {
        DataError::UnsupportedVersion { .. } => {
            "游戏资料包版本与当前启动器不匹配，请更新启动器或重新下载资料包。"
        }
        DataError::DocumentTooLarge { .. } => "游戏资料包体积异常，请重新下载资料包。",
        DataError::LevelOutOfRange { .. }
        | DataError::InvalidLevelRange { .. }
        | DataError::UnsupportedRarity { .. }
        | DataError::MissingTableEntry { .. } => "游戏资料中的数值超出支持范围，请重新下载资料包。",
        _ => "游戏资料包内容损坏或版本不匹配，请重新下载资料包。",
    }
}

/// Describes an HTTP client failure without exposing transport internals.
#[cfg(target_os = "windows")]
pub fn reqwest(error: &reqwest::Error) -> &'static str {
    log::warn!("网络请求失败：{error}");
    if error.is_timeout() {
        "网络请求超时，请检查网络后重试。"
    } else if error.is_connect() {
        "无法连接服务器，请检查网络后重试。"
    } else if error.is_decode() {
        "服务器响应无法识别，请稍后重试。"
    } else if error.is_status() {
        "服务器返回异常状态，请稍后重试。"
    } else {
        "网络请求失败，请检查网络后重试。"
    }
}

/// Replaces storage-engine internals in a local database message with player copy.
///
/// Messages already phrased for players are returned unchanged so business
/// explanations such as "祈愿记录格式无效" survive the mapping.
pub fn local_db(message: &str) -> &str {
    const INTERNAL_MARKERS: [&str; 7] = [
        "SQLite",
        "sqlite",
        "rusqlite",
        "UNIQUE constraint",
        "database is locked",
        "disk I/O error",
        "no such table",
    ];
    if INTERNAL_MARKERS
        .iter()
        .any(|marker| message.contains(marker))
    {
        log::warn!("本机数据库操作失败：{message}");
        "本机数据读写失败，请稍后重试；若持续失败，可在设置中导出诊断包。"
    } else {
        message
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_kinds_map_to_actionable_copy() {
        let missing = std::io::Error::from(ErrorKind::NotFound);
        assert!(io(&missing).contains("找不到"));
        let denied = std::io::Error::from(ErrorKind::PermissionDenied);
        assert!(io(&denied).contains("权限"));
        let full = std::io::Error::from(ErrorKind::StorageFull);
        assert!(io(&full).contains("空间不足"));
    }

    #[test]
    fn json_and_data_failures_hide_parser_details() {
        if let Err(error) = serde_json::from_str::<serde_json::Value>("{") {
            assert!(!json(&error).contains("line"));
        }
        let data = DataError::MissingChecksum;
        assert!(!data_copy(&data).contains("SHA"));
    }

    #[test]
    fn local_db_keeps_player_copy_and_replaces_storage_internals() {
        assert_eq!(local_db("祈愿记录格式无效"), "祈愿记录格式无效");
        assert!(local_db("本机 SQLite 操作失败：database is locked").contains("本机数据读写失败"));
    }

    fn data_copy(error: &genshin_data::error::DataError) -> &'static str {
        data(error)
    }
}
