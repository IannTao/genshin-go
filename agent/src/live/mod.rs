//! Live CN Genshin Impact 7.2.0 read-only memory reader.
//!
//! When loaded inside `YuanShen.exe`, [`read_current_process_snapshot`] reads
//! live character, artifact, equipment, UID, scene, and team state through
//! fault-safe `ReadProcessMemory(GetCurrentProcess(), ...)`. On unsupported
//! builds or uninitialized game states it always fails closed.

mod decoders;
mod il2cpp;
mod memory;
mod reader;
mod schema;
mod wear;

pub(crate) use wear::equip;

use crate::source::{Snapshot, SourceError};

/// Reads one live snapshot from the current Windows game process.
#[cfg(target_os = "windows")]
pub(crate) fn read_current_process_snapshot() -> Result<Snapshot, SourceError> {
    let mem = memory::CurrentProcessMemory::open()
        .ok_or_else(|| SourceError::Unavailable("无法定位当前游戏主模块基址".to_owned()))?;
    reader::LiveReader::new(&mem, mem.module_base()).read_snapshot()
}

/// Fails closed on non-Windows platforms where the game client does not run.
#[cfg(not(target_os = "windows"))]
pub(crate) fn read_current_process_snapshot() -> Result<Snapshot, SourceError> {
    Err(SourceError::Unavailable(
        "实时内存读取仅支持 Windows 客户端".to_owned(),
    ))
}

/// Strictly read-only external snapshot + diagnostics for zero-injection verification.
#[cfg(all(test, target_os = "windows"))]
fn read_external_process_snapshot(pid: u32) -> Result<(Snapshot, reader::LiveDiagnostics), String> {
    let mem = memory::ExternalProcessMemory::open(pid)?;
    reader::LiveReader::new(&mem, mem.module_base())
        .read_snapshot_with_diagnostics()
        .map_err(|error| error.to_string())
}

#[cfg(all(test, target_os = "windows"))]
mod external_verify_tests {
    use std::{env, fmt::Write as _, fs, path::PathBuf};

    use super::read_external_process_snapshot;

    #[test]
    #[ignore = "需要管理员权限只读访问本机运行中的国服 7.2.0 YuanShen.exe（零注入、零写入）"]
    #[expect(
        clippy::too_many_lines,
        reason = "Live read-only verification dumps full JSON snapshot and anchor comparison summary"
    )]
    fn live_ro_verify_running_process() {
        let pid_str = env::var("GENSHIN_GO_RO_PID").unwrap_or_else(|_| {
            panic!("请设置环境变量 GENSHIN_GO_RO_PID 为 YuanShen.exe 进程 PID")
        });
        let pid: u32 = pid_str
            .trim()
            .parse()
            .unwrap_or_else(|error| panic!("GENSHIN_GO_RO_PID 无效（{pid_str}）：{error}"));

        let (snapshot, diag) = read_external_process_snapshot(pid)
            .unwrap_or_else(|error| panic!("只读快照读取失败：{error}"));

        // Second pass to verify fingerprint determinism.
        let (snapshot2, _) = read_external_process_snapshot(pid)
            .unwrap_or_else(|error| panic!("二次只读快照读取失败：{error}"));
        let fp_stable = snapshot.artifacts.len() == snapshot2.artifacts.len()
            && snapshot
                .artifacts
                .iter()
                .zip(&snapshot2.artifacts)
                .all(|(a, b)| a.guid == b.guid && a.fingerprint == b.fingerprint);

        let out_dir =
            env::var("GENSHIN_GO_RO_OUT_DIR").map_or_else(|_| env::temp_dir(), PathBuf::from);
        let json_path = out_dir.join("genshin_go_ro_live_verify.json");
        let txt_path = out_dir.join("genshin_go_ro_live_verify.txt");

        let locked_count = snapshot.artifacts.iter().filter(|a| a.locked).count();
        let equipped_count = snapshot
            .artifacts
            .iter()
            .filter(|a| a.equipped_by.is_some())
            .count();

        let payload = serde_json::json!({
            "status": "ok",
            "pid": pid,
            "pe_timestamp": format!("0x{:08X}", diag.pe_timestamp),
            "uid": snapshot.uid,
            "uid_readable": snapshot.uid.is_some(),
            "scene_id": snapshot.scene_id,
            "team": snapshot.team,
            "characters_count": snapshot.characters.len(),
            "artifacts_count": snapshot.artifacts.len(),
            "equipment_characters_count": snapshot.equipment.len(),
            "locked_artifacts_count": locked_count,
            "equipped_artifacts_count": equipped_count,
            "fingerprint_stable": fp_stable,
            "diagnostics": {
                "raw_avatar_entities": diag.raw_avatar_entities,
                "owned_avatar_list_len": diag.owned_avatar_list_len,
                "extra_avatar_entities": diag.extra_avatar_entities,
                "textmap_delegate_info": diag.textmap_delegate_info,
                "reliquary_bool_counts": diag.reliquary_bool_counts,
                "sample_skill_depots": diag.sample_skill_depots,
            },
            "characters": snapshot.characters,
            "artifacts": snapshot.artifacts,
            "equipment": snapshot.equipment.values().collect::<Vec<_>>(),
        });
        let json_bytes = serde_json::to_vec_pretty(&payload)
            .unwrap_or_else(|error| panic!("序列化 JSON 失败：{error}"));
        fs::write(&json_path, json_bytes)
            .unwrap_or_else(|error| panic!("写入 {} 失败：{error}", json_path.display()));

        let mut report = String::new();
        let _ = writeln!(
            report,
            "=== Genshin-Go Rust Live Read-Only Verify (PID {pid}) ==="
        );
        let _ = writeln!(
            report,
            "pe_timestamp=0x{:08X} uid={:?} scene_id={:?} team={:?}",
            diag.pe_timestamp, snapshot.uid, snapshot.scene_id, snapshot.team
        );
        let _ = writeln!(
            report,
            "characters={} (raw={} owned_list={}) artifacts={} equipped={} locked={} fp_stable={}",
            snapshot.characters.len(),
            diag.raw_avatar_entities,
            diag.owned_avatar_list_len,
            snapshot.artifacts.len(),
            equipped_count,
            locked_count,
            fp_stable
        );
        let _ = writeln!(report, "extra_avatars={:?}", diag.extra_avatar_entities);
        let _ = writeln!(report, "textmap_delegate={:?}", diag.textmap_delegate_info);
        let _ = writeln!(
            report,
            "reliquary_bool_counts={:?}",
            diag.reliquary_bool_counts
        );
        let _ = writeln!(
            report,
            "characters_missing_talents={} sample={:?}",
            diag.characters_missing_talents.len(),
            diag.characters_missing_talents
                .iter()
                .take(5)
                .collect::<Vec<_>>()
        );
        for depot in &diag.sample_skill_depots {
            let _ = writeln!(report, "skill_depot: {depot}");
        }

        let _ = writeln!(report, "\n--- Active Team Characters ---");
        for &guid in &snapshot.team {
            if let Some(ch) = snapshot.characters.iter().find(|c| c.guid == guid) {
                let eq = snapshot.equipment_for(guid);
                let _ = writeln!(
                    report,
                    "  guid=0x{guid:X} cfg={} name={:?} lv={} C{} talents={}/{}/{} equipped={}",
                    ch.config_id,
                    ch.name,
                    ch.level,
                    ch.constellation,
                    ch.talents.normal_attack,
                    ch.talents.elemental_skill,
                    ch.talents.elemental_burst,
                    eq.artifacts.len()
                );
                for item in &eq.artifacts {
                    if let Some(art) = snapshot.artifacts.iter().find(|a| a.guid == item.guid) {
                        let _ = writeln!(
                            report,
                            "    [{:?}] guid=0x{:X} cfg={} set={} lv=+{} {}* main={} subs={:?} lock={} fp={}..",
                            art.slot,
                            art.guid,
                            art.config_id,
                            art.set_id,
                            art.level,
                            art.rarity,
                            art.main_stat,
                            art.sub_stats,
                            art.locked,
                            &art.fingerprint[..12]
                        );
                    }
                }
            }
        }

        let _ = writeln!(report, "\n--- Anchor Artifacts ---");
        for anchor_guid in [
            0x0EE5_6F2E_0014_3B12_u64,
            0x0EE5_6F2E_001C_B442_u64,
            0x0EE5_6F2E_0019_73E0_u64,
        ] {
            if let Some(art) = snapshot.artifacts.iter().find(|a| a.guid == anchor_guid) {
                let _ = writeln!(
                    report,
                    "  guid=0x{:X} cfg={} set={} slot={:?} lv=+{} {}* main={} subs={:?} equipped_by={:?} lock={} fp={}",
                    art.guid,
                    art.config_id,
                    art.set_id,
                    art.slot,
                    art.level,
                    art.rarity,
                    art.main_stat,
                    art.sub_stats,
                    art.equipped_by.map(|g| format!("0x{g:X}")),
                    art.locked,
                    &art.fingerprint[..16]
                );
            } else {
                let _ = writeln!(report, "  guid=0x{anchor_guid:X} NOT FOUND");
            }
        }

        let _ = writeln!(report, "\n--- First 15 Characters ---");
        for ch in snapshot.characters.iter().take(15) {
            let _ = writeln!(
                report,
                "  guid=0x{:X} cfg={} name={:?} lv={} C{} talents={}/{}/{}",
                ch.guid,
                ch.config_id,
                ch.name,
                ch.level,
                ch.constellation,
                ch.talents.normal_attack,
                ch.talents.elemental_skill,
                ch.talents.elemental_burst
            );
        }

        fs::write(&txt_path, &report)
            .unwrap_or_else(|error| panic!("写入 {} 失败：{error}", txt_path.display()));
        eprintln!(
            "OK: wrote {} and {} (chars={}, artifacts={}, fp_stable={})",
            json_path.display(),
            txt_path.display(),
            snapshot.characters.len(),
            snapshot.artifacts.len(),
            fp_stable
        );
    }
}
