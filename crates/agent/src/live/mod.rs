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

/// Read-only scan of every runtime IL2CPP method name to locate wear entry points.
#[cfg(all(test, target_os = "windows"))]
mod wear_entry_scan_tests {
    use std::{
        collections::{HashMap, HashSet},
        env,
        fmt::Write as _,
        fs,
        path::PathBuf,
    };

    use super::{
        il2cpp::Il2CppInspector,
        memory::{ExternalProcessMemory, MemoryReader, is_plausible_pointer},
        schema,
    };

    /// Method-name fragments that may mark an equip/wear entry point.
    const METHOD_KEYWORDS: &[&str] = &[
        "equip",
        "relic",
        "wear",
        "artifact",
        "takeoff",
        "take_off",
        "puton",
        "put_on",
        "reliquary",
    ];

    /// Class-name fragments whose complete method table is worth reviewing.
    const CLASS_KEYWORDS: &[&str] = &["relic", "equip", "wear", "artifact", "avatar"];

    /// Gameplay classes that hold equipment state even when method names are opaque.
    const KNOWN_CLASSES: &[&str] = &[
        "HDAGEENEGPJ",
        "PIDAHDPFKBG",
        "NGCHJLOGLKJ",
        "HBIJFOJIFAH",
        "CJJDJJNDMEP",
        "LOPOKBINJOP",
        "DFHAIDJGOEG",
        "NetworkManager",
    ];

    /// Method-name fragments that may mark a network request or equipment update.
    const OBJECT_METHOD_KEYWORDS: &[&str] = &[
        "equip",
        "relic",
        "wear",
        "artifact",
        "reliquary",
        "send",
        "req",
        "rpc",
        "packet",
        "network",
    ];

    /// Field-name fragments that identify equipment state and request payload classes.
    const FIELD_KEYWORDS: &[&str] = &[
        "equipguid",
        "equiplist",
        "equiptype",
        "wearequip",
        "avatarguid",
        "relicguid",
        "itemguid",
    ];

    fn matches_any(name: &str, keywords: &[&str]) -> bool {
        let lower = name.to_ascii_lowercase();
        keywords.iter().any(|keyword| lower.contains(keyword))
    }

    fn format_entry(
        class_index: usize,
        class_name: &str,
        klass: u64,
        method_index: usize,
        method: &super::il2cpp::MethodDesc,
        module_base: u64,
    ) -> String {
        let rva = method.pointer.saturating_sub(module_base);
        format!(
            "idx={class_index} class={class_name} klass=0x{klass:X} m={method_index} \
             name={} entry=YS+0x{rva:X} mi=0x{:X} mdef=0x{:X}\n",
            method.name, method.method_info, method.method_def
        )
    }

    /// Dumps every field and method of one runtime class into `out`.
    fn dump_class_methods<M: MemoryReader>(
        inspector: &mut Il2CppInspector<'_, M>,
        klass: u64,
        class_name: &str,
        module_base: u64,
        out: &mut String,
        object_matches: &mut String,
    ) {
        let fields = inspector.read_fields(klass).unwrap_or_default();
        let Some(methods) = inspector.read_methods(klass) else {
            let _ = writeln!(
                out,
                "### class={class_name} klass=0x{klass:X} fields={} methods=0",
                fields.len()
            );
            for field in &fields {
                let static_mark = if field.is_static { " [static]" } else { "" };
                let _ = writeln!(out, "  f +0x{:X} {}{static_mark}", field.offset, field.name);
            }
            return;
        };
        let _ = writeln!(
            out,
            "### class={class_name} klass=0x{klass:X} fields={} methods={}",
            fields.len(),
            methods.len()
        );
        for field in &fields {
            let static_mark = if field.is_static { " [static]" } else { "" };
            let _ = writeln!(out, "  f +0x{:X} {}{static_mark}", field.offset, field.name);
        }
        for (method_index, method) in methods.iter().enumerate() {
            let _ = write!(
                out,
                "{}",
                format_entry(0, class_name, klass, method_index, method, module_base)
            );
            if matches_any(&method.name, OBJECT_METHOD_KEYWORDS) {
                let _ = write!(
                    object_matches,
                    "{}",
                    format_entry(0, class_name, klass, method_index, method, module_base)
                );
            }
        }
    }

    /// Scans readable process memory for decrypted equipment-related metadata strings.
    ///
    /// Returns the human-readable report and every `(string address, suffix)` pair
    /// that may be an IL2CPP method name, so a second pass can map it to a method.
    fn scan_process_strings(mem: &ExternalProcessMemory) -> (String, Vec<(u64, String)>) {
        let mut out = String::new();
        let mut seen = HashSet::new();
        let mut candidates = HashMap::new();
        for (base, size) in mem.readable_regions() {
            let mut chunk = vec![0_u8; 1 << 20];
            let mut offset = 0_usize;
            while offset < size {
                let len = (size - offset).min(chunk.len());
                if mem
                    .read_bytes(base.saturating_add(offset as u64), &mut chunk[..len])
                    .is_none()
                {
                    offset = offset.saturating_add(len);
                    continue;
                }
                let mut run_start = 0_usize;
                let mut in_run = false;
                for index in 0..len {
                    let byte = chunk[index];
                    let printable = (0x20..=0x7E).contains(&byte);
                    if printable && !in_run {
                        run_start = index;
                        in_run = true;
                    }
                    if (!printable || index + 1 == len) && in_run {
                        let end = if printable { index + 1 } else { index };
                        if end.saturating_sub(run_start) >= 6
                            && let Ok(text) = std::str::from_utf8(&chunk[run_start..end])
                        {
                            let lower = text.to_ascii_lowercase();
                            if ["equip", "relic", "wear", "reliquary"]
                                .iter()
                                .any(|keyword| lower.contains(keyword))
                            {
                                let address = base
                                    .saturating_add(offset as u64)
                                    .saturating_add(run_start as u64);
                                if seen.insert(text.to_owned()) {
                                    let _ = writeln!(out, "0x{address:X} {text}");
                                }
                                for (position, _) in text.char_indices() {
                                    let suffix = &text[position..];
                                    if suffix.len() >= 5
                                        && suffix
                                            .bytes()
                                            .next()
                                            .is_some_and(|byte| byte.is_ascii_alphabetic())
                                    {
                                        candidates.insert(
                                            address.saturating_add(position as u64),
                                            suffix.to_owned(),
                                        );
                                    }
                                }
                            }
                        }
                        in_run = false;
                    }
                }
                offset = offset.saturating_add(len.saturating_sub(256));
                if len < chunk.len() {
                    break;
                }
                if out.lines().count() >= 8_000 {
                    return (out, candidates.into_iter().collect());
                }
            }
        }
        (out, candidates.into_iter().collect())
    }

    /// Maps candidate metadata strings to runtime methods through encoded name pointers.
    ///
    /// IL2CPP stores `method_def + 0x08 = name_address - METHOD_NAME_ADD` and
    /// `method_info + 0x30 = method_def`. This resolves names even when the
    /// owning class's method table has not been initialized yet.
    fn resolve_named_methods(
        mem: &ExternalProcessMemory,
        candidates: &[(u64, String)],
        module_base: u64,
    ) -> String {
        let mut encoded: HashMap<u64, &str> = HashMap::new();
        for (address, name) in candidates {
            encoded.insert(address.wrapping_sub(schema::METHOD_NAME_ADD), name);
        }
        if encoded.is_empty() {
            return "# 没有候选方法名字符串\n".to_owned();
        }

        let mut method_defs: HashMap<u64, &str> = HashMap::new();
        for (base, size) in mem.readable_regions() {
            let mut chunk = vec![0_u8; 1 << 20];
            let mut offset = 0_usize;
            while offset < size {
                let len = (size - offset).min(chunk.len());
                let address = base.saturating_add(offset as u64);
                if mem.read_bytes(address, &mut chunk[..len]).is_some() {
                    for (index, bytes) in chunk[..len].as_chunks::<8>().0.iter().enumerate() {
                        let value = u64::from_le_bytes(*bytes);
                        if let Some(name) = encoded.get(&value) {
                            let Some(method_def) = address
                                .checked_add(index as u64 * 8)
                                .and_then(|address| address.checked_sub(0x08))
                            else {
                                continue;
                            };
                            if is_plausible_pointer(method_def) {
                                method_defs.insert(method_def, name);
                            }
                        }
                    }
                }
                offset = offset.saturating_add(len);
                if len < chunk.len() {
                    break;
                }
            }
        }
        if method_defs.is_empty() {
            return "# 未找到 method_def 名称指针\n".to_owned();
        }

        let mut out = String::new();
        let mut seen = HashSet::new();
        for (base, size) in mem.readable_regions() {
            let mut chunk = vec![0_u8; 1 << 20];
            let mut offset = 0_usize;
            while offset < size {
                let len = (size - offset).min(chunk.len());
                let address = base.saturating_add(offset as u64);
                if mem.read_bytes(address, &mut chunk[..len]).is_some() {
                    for (index, bytes) in chunk[..len].as_chunks::<8>().0.iter().enumerate() {
                        let value = u64::from_le_bytes(*bytes);
                        let Some(name) = method_defs.get(&value) else {
                            continue;
                        };
                        let Some(method_info) = address
                            .checked_add(index as u64 * 8)
                            .and_then(|address| address.checked_sub(schema::METHOD_DEF_OFF))
                        else {
                            continue;
                        };
                        let Some(pointer) =
                            mem.read_u64(method_info.saturating_add(schema::METHOD_POINTER_OFF))
                        else {
                            continue;
                        };
                        if !is_plausible_pointer(pointer)
                            || !seen.insert((name.to_string(), pointer))
                        {
                            continue;
                        }
                        let rva = pointer.saturating_sub(module_base);
                        let _ = writeln!(
                            out,
                            "name={name} mdef=0x{value:X} mi=0x{method_info:X} \
                             entry=YS+0x{rva:X} ptr=0x{pointer:X}"
                        );
                    }
                }
                offset = offset.saturating_add(len);
                if len < chunk.len() {
                    break;
                }
                if out.lines().count() >= 512 {
                    return out;
                }
            }
        }
        out
    }

    /// Reads the singleton table, then dumps actual item/avatar/entity class methods.
    #[expect(
        clippy::too_many_lines,
        reason = "Read-only diagnostic walks singleton, item, and entity containers in one pass"
    )]
    fn scan_object_method_tables<M: MemoryReader>(
        mem: &M,
        inspector: &mut Il2CppInspector<'_, M>,
        module_base: u64,
    ) -> (String, String) {
        let mut out = String::new();
        let mut object_matches = String::new();
        let Some(global_static) = mem
            .read_u64(module_base.saturating_add(schema::RVA_GLOBAL_STATIC))
            .filter(|&address| is_plausible_pointer(address))
        else {
            return ("# globalStatic 不可读\n".to_owned(), object_matches);
        };
        let Some(manager) = mem
            .read_u64(global_static.saturating_add(schema::GSTATIC_SINGLETON_MANAGER))
            .filter(|&address| is_plausible_pointer(address))
        else {
            return ("# SingletonManager 不可读\n".to_owned(), object_matches);
        };
        let Some(dict) = mem
            .read_u64(manager.saturating_add(schema::SINGLETON_MGR_DICT_OFF))
            .filter(|&address| is_plausible_pointer(address))
        else {
            return ("# SingletonManager 字典不可读\n".to_owned(), object_matches);
        };

        let mut singletons: Vec<(String, u64)> = Vec::new();
        inspector.for_each_dict_entry(dict, 4096, |layout, entry| {
            let Some(key_ptr) = mem.read_u64(entry.saturating_add(layout.key_off)) else {
                return;
            };
            let Some(value) = mem.read_u64(entry.saturating_add(layout.val_off)) else {
                return;
            };
            if !is_plausible_pointer(value) {
                return;
            }
            if let Some(key) = mem.read_il2cpp_string(key_ptr) {
                singletons.push((key, value));
            }
        });

        let _ = writeln!(out, "singletons={}", singletons.len());
        let mut dumped: HashSet<u64> = HashSet::new();
        for (key, value) in &singletons {
            let Some(class_name) = inspector.object_class_name(*value) else {
                continue;
            };
            let Some(klass) = mem.read_u64(*value) else {
                continue;
            };
            if dumped.insert(klass) {
                dump_class_methods(
                    inspector,
                    klass,
                    &class_name,
                    module_base,
                    &mut out,
                    &mut object_matches,
                );
            }
            let _ = writeln!(out, "singleton={key} class={class_name} obj=0x{value:X}");
        }

        if let Some((_, item_module)) = singletons
            .iter()
            .find(|(key, _)| key == schema::SINGLETON_ITEM_MODULE)
        {
            let item_dict = mem
                .read_u64(item_module.saturating_add(schema::ITEM_MODULE_DICT_OFF))
                .filter(|&address| is_plausible_pointer(address));
            if let Some(item_dict) = item_dict {
                let mut item_objects: Vec<u64> = Vec::new();
                inspector.for_each_dict_entry(item_dict, 8192, |layout, entry| {
                    let Some(wrapper) = mem.read_u64(entry.saturating_add(layout.val_off)) else {
                        return;
                    };
                    if !is_plausible_pointer(wrapper) {
                        return;
                    }
                    if let Some(item) = mem
                        .read_u64(wrapper.saturating_add(schema::ITEM_WRAPPER_INNER_OFF))
                        .filter(|&address| is_plausible_pointer(address))
                    {
                        item_objects.push(item);
                    }
                });
                let mut classes: HashMap<u64, (String, usize)> = HashMap::new();
                for item in &item_objects {
                    let Some(class_name) = inspector.object_class_name(*item) else {
                        continue;
                    };
                    let Some(klass) = mem.read_u64(*item) else {
                        continue;
                    };
                    classes
                        .entry(klass)
                        .and_modify(|(_, count)| *count += 1)
                        .or_insert((class_name, 1));
                }
                let _ = writeln!(
                    out,
                    "\nitem_objects={} item_classes={}",
                    item_objects.len(),
                    classes.len()
                );
                let mut ordered: Vec<_> = classes.into_iter().collect();
                ordered.sort_by_key(|(_, (_, count))| std::cmp::Reverse(*count));
                for (klass, (class_name, count)) in ordered {
                    let _ = writeln!(out, "\nitem_class={class_name} count={count}");
                    dump_class_methods(
                        inspector,
                        klass,
                        &class_name,
                        module_base,
                        &mut out,
                        &mut object_matches,
                    );
                }
            }
        }

        if let Some((_, entity_module)) = singletons
            .iter()
            .find(|(key, _)| key == schema::SINGLETON_ENTITY_MODULE)
        {
            let entity_dict = mem
                .read_u64(entity_module.saturating_add(schema::ENTITY_MODULE_DICT_OFF))
                .filter(|&address| is_plausible_pointer(address));
            if let Some(entity_dict) = entity_dict {
                let mut entities: Vec<u64> = Vec::new();
                inspector.for_each_dict_entry(entity_dict, 8192, |layout, entry| {
                    let Some(value) = mem.read_u64(entry.saturating_add(layout.val_off)) else {
                        return;
                    };
                    if is_plausible_pointer(value) {
                        entities.push(value);
                    }
                });
                let mut classes: HashMap<u64, (String, usize)> = HashMap::new();
                for entity in entities {
                    let Some(klass) = mem.read_u64(entity) else {
                        continue;
                    };
                    let Some(class_name) = inspector.class_name(klass) else {
                        continue;
                    };
                    classes
                        .entry(klass)
                        .and_modify(|(_, count)| *count += 1)
                        .or_insert((class_name, 1));
                }
                let _ = writeln!(out, "\nentity_classes={}", classes.len());
                let mut ordered: Vec<_> = classes.into_iter().collect();
                ordered.sort_by_key(|(_, (_, count))| std::cmp::Reverse(*count));
                for (klass, (class_name, count)) in ordered {
                    let _ = writeln!(out, "\nentity_class={class_name} count={count}");
                    dump_class_methods(
                        inspector,
                        klass,
                        &class_name,
                        module_base,
                        &mut out,
                        &mut object_matches,
                    );
                }
            }
        }

        (out, object_matches)
    }

    #[test]
    #[ignore = "需要管理员权限只读访问本机运行中的国服 7.2.0 YuanShen.exe（零注入、零写入）"]
    #[expect(
        clippy::too_many_lines,
        reason = "Read-only scan formats method candidates, class tables, and known gameplay classes"
    )]
    fn live_wear_entry_scan_running_process() {
        let pid_str = env::var("GENSHIN_GO_RO_PID").unwrap_or_else(|_| {
            panic!("请设置环境变量 GENSHIN_GO_RO_PID 为 YuanShen.exe 进程 PID")
        });
        let pid: u32 = pid_str
            .trim()
            .parse()
            .unwrap_or_else(|error| panic!("GENSHIN_GO_RO_PID 无效（{pid_str}）：{error}"));

        let mem = ExternalProcessMemory::open(pid)
            .unwrap_or_else(|error| panic!("只读打开进程失败：{error}"));
        let module_base = mem.module_base();
        let timestamp = mem
            .read_pe_timestamp(module_base)
            .unwrap_or_else(|| panic!("无法读取 YuanShen.exe PE 时间戳"));
        assert!(
            timestamp == schema::PINNED_PE_TIMESTAMP,
            "PE=0x{timestamp:08X} 不在已验证列表（期望 0x{:08X}）",
            schema::PINNED_PE_TIMESTAMP
        );

        let mut inspector = Il2CppInspector::new(&mem, module_base)
            .unwrap_or_else(|| panic!("IL2CPP 元数据池尚未就绪"));
        let mut entries = inspector
            .type_def_classes()
            .unwrap_or_else(|| panic!("无法读取运行时类型定义表"));
        if let Some(runtime) = inspector.runtime_type_classes() {
            entries.extend(runtime);
        }
        if let Some(meta) = inspector.meta_type_classes() {
            entries.extend(meta);
        }

        let mut seen = HashSet::new();
        let mut unique_classes = Vec::new();
        for (index, klass) in entries {
            if seen.insert(klass) {
                unique_classes.push((index, klass));
            }
        }

        let mut method_matches = String::new();
        let mut class_tables = String::new();
        let mut known_tables = String::new();
        let mut field_matches = String::new();
        let mut method_count = 0_usize;
        let mut class_match_count = 0_usize;
        let mut field_match_count = 0_usize;
        // Optional complete `RVA class.method` map. Enabled with
        // `GENSHIN_GO_WEAR_FULL_METHODS=1`; the ETW stack analysis uses it to
        // name every frame of a captured call stack.
        let full_map_enabled = env::var("GENSHIN_GO_WEAR_FULL_METHODS").as_deref() == Ok("1");
        let mut full_map = String::new();

        for (scanned, &(index, klass)) in unique_classes.iter().enumerate() {
            if scanned % 4096 == 0 {
                eprintln!(
                    "wear scan: {scanned}/{} classes, {method_count} methods",
                    unique_classes.len()
                );
            }
            let Some(class_name) = inspector.class_name(klass) else {
                continue;
            };
            let Some(methods) = inspector.read_methods(klass) else {
                continue;
            };
            method_count += methods.len();

            let fields = inspector.read_fields(klass).unwrap_or_default();
            if fields
                .iter()
                .any(|field| matches_any(&field.name, FIELD_KEYWORDS))
            {
                field_match_count += 1;
                let _ = writeln!(
                    field_matches,
                    "### idx={index} class={class_name} klass=0x{klass:X} fields={}",
                    fields.len()
                );
                for field in &fields {
                    let static_mark = if field.is_static { " [static]" } else { "" };
                    let _ = writeln!(
                        field_matches,
                        "  f +0x{:X} {}{static_mark}",
                        field.offset, field.name
                    );
                }
                for (method_index, method) in methods.iter().enumerate() {
                    let _ = write!(
                        field_matches,
                        "{}",
                        format_entry(index, &class_name, klass, method_index, method, module_base)
                    );
                }
            }

            if matches_any(&class_name, CLASS_KEYWORDS) {
                class_match_count += 1;
                let _ = writeln!(
                    class_tables,
                    "### idx={index} class={class_name} klass=0x{klass:X} methods={}",
                    methods.len()
                );
                for (method_index, method) in methods.iter().enumerate() {
                    let _ = write!(
                        class_tables,
                        "{}",
                        format_entry(index, &class_name, klass, method_index, method, module_base)
                    );
                }
            }

            if KNOWN_CLASSES.contains(&class_name.as_str()) {
                let _ = writeln!(
                    known_tables,
                    "### idx={index} class={class_name} klass=0x{klass:X} methods={}",
                    methods.len()
                );
                for (method_index, method) in methods.iter().enumerate() {
                    let _ = write!(
                        known_tables,
                        "{}",
                        format_entry(index, &class_name, klass, method_index, method, module_base)
                    );
                }
            }

            for (method_index, method) in methods.iter().enumerate() {
                if matches_any(&method.name, METHOD_KEYWORDS) {
                    let _ = write!(
                        method_matches,
                        "{}",
                        format_entry(index, &class_name, klass, method_index, method, module_base)
                    );
                }
            }

            if full_map_enabled {
                for (method_index, method) in methods.iter().enumerate() {
                    let _ = write!(
                        full_map,
                        "{}",
                        format_entry(index, &class_name, klass, method_index, method, module_base)
                    );
                }
            }
        }

        let (object_tables, object_matches) =
            scan_object_method_tables(&mem, &mut inspector, module_base);
        let (process_strings, string_candidates) = scan_process_strings(&mem);
        let resolved_methods = resolve_named_methods(&mem, &string_candidates, module_base);

        let out_dir = env::var("GENSHIN_GO_WEAR_SCAN_OUT_DIR")
            .map_or_else(|_| env::temp_dir(), PathBuf::from);
        let path = out_dir.join("genshin_go_wear_entry_scan.txt");
        let mut report = String::new();
        let _ = writeln!(
            report,
            "# Genshin-Go wear entry scan\npid={pid} base=0x{module_base:X} \
             pe=0x{timestamp:08X} type_defs={} unique_classes={} methods={method_count} \
             class_matches={class_match_count} method_matches={} field_matches={field_match_count}",
            schema::TYPE_DEF_TABLE_LEN,
            unique_classes.len(),
            method_matches.lines().count()
        );
        report.push_str("\n## METHOD NAME MATCHES\n");
        report.push_str(&method_matches);
        report.push_str("\n## CLASS FIELD MATCHES\n");
        report.push_str(&field_matches);
        report.push_str("\n## CLASS NAME MATCHES\n");
        report.push_str(&class_tables);
        report.push_str("\n## KNOWN GAMEPLAY CLASSES\n");
        report.push_str(&known_tables);
        report.push_str("\n## OBJECT METHOD NAME MATCHES\n");
        report.push_str(&object_matches);
        report.push_str("\n## OBJECT METHOD TABLES\n");
        report.push_str(&object_tables);
        report.push_str("\n## PROCESS EQUIPMENT STRINGS\n");
        report.push_str(&process_strings);
        report.push_str("\n## RESOLVED EQUIP METHODS\n");
        report.push_str(&resolved_methods);

        fs::write(&path, &report)
            .unwrap_or_else(|error| panic!("写入 {} 失败：{error}", path.display()));

        if full_map_enabled {
            let map_path = out_dir.join("genshin_go_wear_method_map.txt");
            fs::write(&map_path, &full_map)
                .unwrap_or_else(|error| panic!("写入 {} 失败：{error}", map_path.display()));
            eprintln!(
                "OK full method map: {} (methods={})",
                map_path.display(),
                full_map.lines().count()
            );
        }

        eprintln!(
            "OK: {} (classes={}, methods={}, method_matches={})",
            path.display(),
            unique_classes.len(),
            method_count,
            method_matches.lines().count()
        );
    }
}
