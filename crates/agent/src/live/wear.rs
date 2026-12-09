//! Live in-game artifact wear execution.
//!
//! The launcher never sends item IDs or raw packets. It sends the instance
//! GUID, slot, and the fingerprint it resolved from the agent warehouse. This
//! module re-validates the instance and delegates the actual equipment change
//! to the client routine for the verified build. Unsupported builds, unreadable
//! state, and unknown entry points fail closed.
//!
//! Until the 7.2.0 client entry is confirmed, the first wear attempt performs a
//! read-only scan of the in-game singleton managers and writes the candidate
//! methods to `%TEMP%\genshin_go_wear_scan.txt`. That gives the next
//! build-pinning step real method names, parameter owners, and entry addresses
//! without writing to the game or fabricating a server request.

use genshin_go_proxy_protocol::ArtifactSlot;

#[cfg(target_os = "windows")]
use std::{env, fs, path::PathBuf, sync::Once};

#[cfg(target_os = "windows")]
use super::{
    il2cpp::Il2CppInspector,
    memory::{CurrentProcessMemory, MemoryReader, is_plausible_pointer},
    schema,
};

/// One-time guard so a failed wear only probes the client once.
#[cfg(target_os = "windows")]
static SCAN: Once = Once::new();

/// Equips one artifact onto one owned character through the client routine.
///
/// The caller has already verified that the character and artifact exist and
/// that the fingerprint matches the current warehouse snapshot. This function
/// only performs the write and reports the client result.
#[cfg(target_os = "windows")]
pub(crate) fn equip(
    _character_guid: u64,
    _slot: ArtifactSlot,
    _artifact_guid: u64,
) -> Result<(), String> {
    SCAN.call_once(|| {
        if let Err(error) = scan_candidates() {
            eprintln!("genshin-go agent wear scan failed: {error}");
        }
    });
    Err(format!(
        "当前构建尚未确认穿戴入口，代理保持只读；只读扫描结果已写入 {}",
        scan_path().display()
    ))
}

/// Fails closed on platforms where the game client does not run.
#[cfg(not(target_os = "windows"))]
pub(crate) fn equip(
    _character_guid: u64,
    _slot: ArtifactSlot,
    _artifact_guid: u64,
) -> Result<(), String> {
    Err("实时穿戴仅支持 Windows 客户端".to_owned())
}

/// Returns the diagnostic path used by the one-time wear scan.
#[cfg(target_os = "windows")]
fn scan_path() -> PathBuf {
    env::temp_dir().join("genshin_go_wear_scan.txt")
}

/// Scans singleton managers and known gameplay modules for wear-like methods.
///
/// The scan is read-only and intentionally fails closed: it never invokes a
/// candidate. It exists to pin the next verified client entry.
#[cfg(target_os = "windows")]
fn scan_candidates() -> Result<PathBuf, String> {
    let mem =
        CurrentProcessMemory::open().ok_or_else(|| "无法定位当前游戏主模块基址".to_owned())?;
    let timestamp = mem
        .read_pe_timestamp(mem.module_base())
        .ok_or_else(|| "无法读取 YuanShen.exe PE 文件头".to_owned())?;
    if timestamp != schema::PINNED_PE_TIMESTAMP {
        return Err(format!("PE=0x{timestamp:08X} 不在已验证列表，代理保持只读"));
    }
    let global_static = mem
        .read_u64(mem.module_base().wrapping_add(schema::RVA_GLOBAL_STATIC))
        .filter(|&address| is_plausible_pointer(address))
        .ok_or_else(|| "游戏全局静态表尚未初始化".to_owned())?;
    let mut inspector = Il2CppInspector::new(&mem, mem.module_base())
        .ok_or_else(|| "IL2CPP 元数据池尚未就绪".to_owned())?;
    let manager = mem
        .read_u64(global_static.wrapping_add(schema::GSTATIC_SINGLETON_MANAGER))
        .filter(|&address| is_plausible_pointer(address))
        .ok_or_else(|| "SingletonManager 尚未初始化".to_owned())?;
    let dict = mem
        .read_u64(manager.wrapping_add(schema::SINGLETON_MGR_DICT_OFF))
        .filter(|&address| is_plausible_pointer(address))
        .ok_or_else(|| "SingletonManager 字典尚未初始化".to_owned())?;

    let mut entries: Vec<(String, u64)> = Vec::new();
    inspector.for_each_dict_entry(dict, 4096, |layout, entry| {
        let Some(key_ptr) = mem.read_u64(entry.wrapping_add(layout.key_off)) else {
            return;
        };
        let Some(value) = mem.read_u64(entry.wrapping_add(layout.val_off)) else {
            return;
        };
        if !is_plausible_pointer(value) {
            return;
        }
        if let Some(key) = mem.read_il2cpp_string(key_ptr) {
            entries.push((key, value));
        }
    });

    let mut lines = Vec::new();
    for (key, value) in entries {
        let Some(class_name) = inspector.object_class_name(value) else {
            continue;
        };
        let Some(klass) = mem.read_u64(value) else {
            continue;
        };
        let Some(methods) = inspector.read_methods(klass) else {
            continue;
        };
        for method in methods {
            if is_wear_candidate_name(&method.name) && method.pointer != 0 {
                lines.push(format!(
                    "singleton={key} class={class_name} method={} entry=0x{:X}",
                    method.name, method.pointer
                ));
            }
        }
    }

    for class_name in [
        "HDAGEENEGPJ",
        "PIDAHDPFKBG",
        "NGCHJLOGLKJ",
        "HBIJFOJIFAH",
        "CJJDJJNDMEP",
        "LOPOKBINJOP",
    ] {
        let Some(klass) = inspector.find_class(class_name) else {
            continue;
        };
        let Some(methods) = inspector.read_methods(klass) else {
            continue;
        };
        for method in methods {
            if is_wear_candidate_name(&method.name) && method.pointer != 0 {
                lines.push(format!(
                    "class={class_name} method={} entry=0x{:X}",
                    method.name, method.pointer
                ));
            }
        }
    }

    lines.sort();
    lines.dedup();
    let path = scan_path();
    fs::write(&path, lines.join("\n"))
        .map_err(|error| format!("无法写入 {}：{error}", path.display()))?;
    Ok(path)
}

/// Returns whether a method name looks like a client equip entry point.
#[cfg(target_os = "windows")]
fn is_wear_candidate_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("equip") || lower.contains("relic") || lower.contains("wear")
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::is_wear_candidate_name;

    #[test]
    fn wear_candidate_filter_matches_equip_and_relic_names() {
        assert!(is_wear_candidate_name("EquipRelic"));
        assert!(is_wear_candidate_name("WearEquipReq"));
        assert!(is_wear_candidate_name("GetRelicData"));
        assert!(!is_wear_candidate_name("UpdateAvatarData"));
        assert!(!is_wear_candidate_name("get_Instance"));
    }
}
