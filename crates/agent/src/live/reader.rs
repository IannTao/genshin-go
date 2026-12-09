//! Live CN 7.2.0 read-only snapshot reader backed by [`MemoryReader`].

use std::collections::{BTreeMap, HashMap, HashSet};

use genshin_go_proxy_protocol::{
    Artifact, ArtifactSlot, Character, CharacterEquipment, EquippedArtifact, TalentLevels,
};

use crate::source::{Snapshot, SourceError};

use super::{
    decoders::{NativeClassResolver, SafeTable2D, SboxTable},
    il2cpp::Il2CppInspector,
    memory::{MemoryReader, is_plausible_pointer},
    schema,
};

const MAX_SINGLETONS: usize = 2048;
const MAX_ENTITIES: usize = 4096;
const MAX_ITEMS: usize = 32_768;
const MAX_EXCEL_ROWS: usize = 32_768;
const MAX_TEAM_SIZE: usize = 16;
const MAX_OWNED_AVATARS: usize = 512;
const MAX_EQUIP_LIST: usize = 16;
const MAX_APPEND_PROPS: usize = 16;

/// Extra read-only inspection data collected on request for external verification.
#[derive(Clone, Debug, Default)]
pub(crate) struct LiveDiagnostics {
    /// PE `TimeDateStamp` read from `YuanShen.exe`.
    pub(crate) pe_timestamp: u32,
    /// Number of `LOPOKBINJOP` entities before filtering by `owned_avatar_guids`.
    pub(crate) raw_avatar_entities: usize,
    /// Number of GUIDs in `NGCHJLOGLKJ + 0xC8`.
    pub(crate) owned_avatar_list_len: usize,
    /// Extra `LOPOKBINJOP` GUIDs + config IDs not present in `NGCHJLOGLKJ + 0xC8`.
    pub(crate) extra_avatar_entities: Vec<(u64, u32)>,
    /// `TextMap` delegate (`GStatic + 0x2BBF8`) target class & method RVA if present.
    pub(crate) textmap_delegate_info: Option<String>,
    /// Byte non-zero counts across `CJJDJJNDMEP` candidate lock offsets and `JFJIGGNEAEH` bytes.
    pub(crate) reliquary_bool_counts: BTreeMap<String, usize>,
    /// Number of characters missing any of `(NA, ES, EB)` in `proudSkillLevelMap`.
    pub(crate) characters_missing_talents: Vec<(u32, Vec<(u32, u32)>)>,
    /// Sample `ALFCDOBDDFP` skill arrays for the first few depots.
    pub(crate) sample_skill_depots: Vec<String>,
}

struct SkillDepotConfig {
    energy_skill: u32,
    arrays: [Vec<u32>; 3],
}

struct AvatarConfig {
    icon_name: Option<String>,
    name_hash: u32,
}

/// Reads complete read-only snapshots from CN Genshin Impact 7.2.0 memory.
pub(crate) struct LiveReader<'a, M: MemoryReader> {
    mem: &'a M,
    module_base: u64,
}

impl<'a, M: MemoryReader> LiveReader<'a, M> {
    /// Creates a reader targeting `module_base` in `mem`.
    pub(crate) const fn new(mem: &'a M, module_base: u64) -> Self {
        Self { mem, module_base }
    }

    /// Reads one verified snapshot, failing closed on unsupported builds or uninitialized state.
    pub(crate) fn read_snapshot(&self) -> Result<Snapshot, SourceError> {
        self.read_snapshot_inner(None)
    }

    /// Reads one verified snapshot together with read-only field diagnostics.
    #[cfg(all(test, target_os = "windows"))]
    pub(crate) fn read_snapshot_with_diagnostics(
        &self,
    ) -> Result<(Snapshot, LiveDiagnostics), SourceError> {
        let mut diag = LiveDiagnostics::default();
        let snapshot = self.read_snapshot_inner(Some(&mut diag))?;
        Ok((snapshot, diag))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Top-level snapshot assembly coordinates build checks, decoders, modules, and cross-references in one pass"
    )]
    fn read_snapshot_inner(
        &self,
        mut diag: Option<&mut LiveDiagnostics>,
    ) -> Result<Snapshot, SourceError> {
        let timestamp = self
            .mem
            .read_pe_timestamp(self.module_base)
            .ok_or_else(|| {
                SourceError::Unavailable("无法读取 YuanShen.exe PE 文件头".to_owned())
            })?;
        if let Some(d) = diag.as_deref_mut() {
            d.pe_timestamp = timestamp;
        }
        if timestamp != schema::PINNED_PE_TIMESTAMP {
            return Err(SourceError::UnsupportedBuild(format!(
                "PE=0x{timestamp:08X}（仅支持国服 {} / 0x{:08X}）",
                schema::PINNED_GAME_BUILD,
                schema::PINNED_PE_TIMESTAMP
            )));
        }

        let global_static = self
            .mem
            .read_u64(self.module_base.wrapping_add(schema::RVA_GLOBAL_STATIC))
            .filter(|&addr| is_plausible_pointer(addr))
            .ok_or_else(|| {
                SourceError::Unavailable("游戏全局静态表尚未初始化，请等待进入游戏".to_owned())
            })?;

        let sbox = SboxTable::load(self.mem, self.module_base, global_static)
            .ok_or_else(|| SourceError::Unavailable("配表解码表尚未就绪".to_owned()))?;
        let u32_table = SafeTable2D::load(self.mem, global_static, schema::GSTATIC_SAFE_U32_TABLE)
            .ok_or_else(|| SourceError::Unavailable("SafeUInt32 解码表尚未就绪".to_owned()))?;
        let f64_table = SafeTable2D::load(self.mem, global_static, schema::GSTATIC_SAFE_F64_TABLE)
            .ok_or_else(|| SourceError::Unavailable("SafeDouble 解码表尚未就绪".to_owned()))?;
        let native_resolver = NativeClassResolver::load(self.mem, self.module_base, global_static)
            .ok_or_else(|| SourceError::Unavailable("NativeClass 解析基址尚未就绪".to_owned()))?;
        let mut il2cpp = Il2CppInspector::new(self.mem, self.module_base)
            .ok_or_else(|| SourceError::Unavailable("IL2CPP 元数据池尚未就绪".to_owned()))?;

        if let Some(d) = diag.as_deref_mut() {
            d.textmap_delegate_info = self.inspect_textmap_delegate(&mut il2cpp, global_static);
        }

        let singletons = self.load_singletons(&mut il2cpp, global_static)?;
        let player_module = singletons
            .get(schema::SINGLETON_PLAYER_MODULE)
            .copied()
            .ok_or_else(|| {
                SourceError::Unavailable(format!(
                    "玩家模块尚未初始化（base=0x{:X}, pe=0x{timestamp:08X}, gstatic=0x{global_static:X}, pool_base=0x{:X}, singletons={}）",
                    self.module_base,
                    il2cpp.pool_base(),
                    singletons.len()
                ))
            })?;
        let team_module = singletons
            .get(schema::SINGLETON_TEAM_MODULE)
            .copied()
            .ok_or_else(|| SourceError::Unavailable("队伍模块尚未初始化".to_owned()))?;
        let entity_module = singletons
            .get(schema::SINGLETON_ENTITY_MODULE)
            .copied()
            .ok_or_else(|| SourceError::Unavailable("角色实体模块尚未初始化".to_owned()))?;
        let item_module = singletons
            .get(schema::SINGLETON_ITEM_MODULE)
            .copied()
            .ok_or_else(|| SourceError::Unavailable("背包物品模块尚未初始化".to_owned()))?;

        let (uid, scene_id, nickname, custom_names) =
            self.read_player_state(&mut il2cpp, player_module);
        let team = self.read_u64_list_field(
            &mut il2cpp,
            team_module,
            schema::TEAM_MODULE_ACTIVE_TEAM_OFF,
            MAX_TEAM_SIZE,
        );
        let owned_avatar_list = self.read_u64_list_field(
            &mut il2cpp,
            team_module,
            schema::TEAM_MODULE_OWNED_AVATARS_OFF,
            MAX_OWNED_AVATARS,
        );
        let owned_avatar_set: HashSet<u64> = owned_avatar_list.iter().copied().collect();
        if let Some(d) = diag.as_deref_mut() {
            d.owned_avatar_list_len = owned_avatar_list.len();
        }

        let main_prop_map = self.load_main_prop_table(&mut il2cpp, global_static);
        let affix_map = self.load_affix_table(&mut il2cpp, global_static, &sbox);
        let skill_depot_map =
            self.load_skill_depot_table(&mut il2cpp, global_static, &sbox, diag.as_deref_mut());
        let avatar_cfg_map = self.load_avatar_config_table(&mut il2cpp, global_static);
        let reliquary_cfg_map = self.load_reliquary_config_table(&mut il2cpp, global_static);

        let (characters, equip_to_avatar) = self.read_characters(
            &mut il2cpp,
            entity_module,
            &owned_avatar_set,
            &u32_table,
            &f64_table,
            &skill_depot_map,
            &avatar_cfg_map,
            nickname.as_deref(),
            &custom_names,
            diag.as_deref_mut(),
        );

        let artifacts = self.read_artifacts(
            &mut il2cpp,
            item_module,
            &sbox,
            &native_resolver,
            &main_prop_map,
            &affix_map,
            &reliquary_cfg_map,
            &equip_to_avatar,
            diag,
        );

        let equipment = build_equipment_map(&characters, &artifacts);

        Ok(Snapshot {
            uid,
            scene_id,
            team,
            characters,
            artifacts,
            equipment,
        })
    }

    fn inspect_textmap_delegate(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        global_static: u64,
    ) -> Option<String> {
        let del_obj = self
            .mem
            .read_u64(global_static.wrapping_add(schema::GSTATIC_TEXTMAP_DELEGATE))?;
        if !is_plausible_pointer(del_obj) {
            return None;
        }
        let invoke_ptr = self.mem.read_u64(del_obj.wrapping_add(0x18)).unwrap_or(0);
        let target_obj = self.mem.read_u64(del_obj.wrapping_add(0x40)).unwrap_or(0);
        let method_ptr = self.mem.read_u64(del_obj.wrapping_add(0x28)).unwrap_or(0);
        let target_cls = il2cpp
            .object_class_name(target_obj)
            .unwrap_or_else(|| "null".to_owned());
        let invoke_rva = invoke_ptr.saturating_sub(self.module_base);
        Some(format!(
            "del=0x{del_obj:X} invoke_rva=0x{invoke_rva:X} target=0x{target_obj:X}({target_cls}) method=0x{method_ptr:X}"
        ))
    }

    fn load_singletons(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        global_static: u64,
    ) -> Result<HashMap<String, u64>, SourceError> {
        let mgr = self
            .mem
            .read_u64(global_static.wrapping_add(schema::GSTATIC_SINGLETON_MANAGER))
            .filter(|&addr| is_plausible_pointer(addr))
            .ok_or_else(|| SourceError::Unavailable("SingletonManager 尚未初始化".to_owned()))?;
        let dict = self
            .mem
            .read_u64(mgr.wrapping_add(schema::SINGLETON_MGR_DICT_OFF))
            .filter(|&addr| is_plausible_pointer(addr))
            .ok_or_else(|| {
                SourceError::Unavailable("SingletonManager 字典尚未初始化".to_owned())
            })?;

        let mut singletons = HashMap::new();
        let mem = self.mem;
        let dict_seen = il2cpp.for_each_dict_entry(dict, MAX_SINGLETONS, |layout, entry_addr| {
            let Some(key_ptr) = mem.read_u64(entry_addr.wrapping_add(layout.key_off)) else {
                return;
            };
            let Some(val_ptr) = mem.read_u64(entry_addr.wrapping_add(layout.val_off)) else {
                return;
            };
            if !is_plausible_pointer(val_ptr) {
                return;
            }
            if let Some(key) = mem.read_il2cpp_string(key_ptr) {
                singletons.insert(key, val_ptr);
            }
        });
        if dict_seen.is_none() {
            let dict_cls = il2cpp
                .object_class_name(dict)
                .unwrap_or_else(|| "unknown".to_owned());
            return Err(SourceError::Unavailable(format!(
                "无法解析 SingletonManager 字典布局（mgr=0x{mgr:X}, dict=0x{dict:X}, class={dict_cls}, pool_base=0x{:X}）",
                il2cpp.pool_base()
            )));
        }
        Ok(singletons)
    }

    fn read_player_state(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        player_module: u64,
    ) -> (
        Option<u32>,
        Option<u32>,
        Option<String>,
        HashMap<u32, String>,
    ) {
        let module_uid = self
            .mem
            .read_u32(player_module.wrapping_add(schema::PLAYER_MODULE_UID_OFF))
            .unwrap_or(0);
        let raw_scene_id = self
            .mem
            .read_u32(player_module.wrapping_add(schema::PLAYER_MODULE_SCENE_ID_OFF))
            .unwrap_or(0);
        let scene_id = (raw_scene_id != 0).then_some(raw_scene_id);

        let player_data = self
            .mem
            .read_u64(player_module.wrapping_add(schema::PLAYER_MODULE_DATA_OFF))
            .filter(|&addr| is_plausible_pointer(addr));

        let mut data_uid = 0_u32;
        let mut nickname = None;
        let mut custom_names = HashMap::new();

        if let Some(pdata) = player_data {
            data_uid = self
                .mem
                .read_u32(pdata.wrapping_add(schema::PLAYER_DATA_UID_OFF))
                .unwrap_or(0);
            if let Some(nick_ptr) = self
                .mem
                .read_u64(pdata.wrapping_add(schema::PLAYER_DATA_NICKNAME_OFF))
            {
                nickname = self
                    .mem
                    .read_il2cpp_string(nick_ptr)
                    .filter(|name| !name.trim().is_empty());
            }
            if let Some(dict_ptr) = self
                .mem
                .read_u64(pdata.wrapping_add(schema::PLAYER_DATA_CUSTOM_NAMES_OFF))
                .filter(|&addr| is_plausible_pointer(addr))
            {
                let mem = self.mem;
                il2cpp.for_each_dict_entry(dict_ptr, 64, |layout, entry_addr| {
                    let Some(avatar_id) = mem.read_u32(entry_addr.wrapping_add(layout.key_off))
                    else {
                        return;
                    };
                    let Some(str_ptr) = mem.read_u64(entry_addr.wrapping_add(layout.val_off))
                    else {
                        return;
                    };
                    if let Some(name) = mem.read_il2cpp_string(str_ptr)
                        && !name.trim().is_empty()
                    {
                        custom_names.insert(avatar_id, name);
                    }
                });
            }
        }

        // Report UID as readable only when verified non-zero and consistent.
        let uid = if data_uid != 0 && (module_uid == 0 || module_uid == data_uid) {
            Some(data_uid)
        } else {
            None
        };

        (uid, scene_id, nickname, custom_names)
    }

    fn read_u64_list_field(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        obj: u64,
        field_off: u64,
        max_len: usize,
    ) -> Vec<u64> {
        self.mem
            .read_u64(obj.wrapping_add(field_off))
            .filter(|&addr| is_plausible_pointer(addr))
            .and_then(|list_obj| il2cpp.read_list_u64(list_obj, max_len))
            .unwrap_or_default()
    }

    fn load_main_prop_table(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        global_static: u64,
    ) -> HashMap<u32, u32> {
        let mut map = HashMap::new();
        let Some(dict) = self
            .mem
            .read_u64(global_static.wrapping_add(schema::GSTATIC_MAIN_PROP_EXCEL))
            .filter(|&addr| is_plausible_pointer(addr))
        else {
            return map;
        };
        let mem = self.mem;
        il2cpp.for_each_dict_entry(dict, MAX_EXCEL_ROWS, |layout, entry_addr| {
            let Some(main_prop_id) = mem.read_u32(entry_addr.wrapping_add(layout.key_off)) else {
                return;
            };
            let Some(val_obj) = mem.read_u64(entry_addr.wrapping_add(layout.val_off)) else {
                return;
            };
            if let Some(fight_prop) =
                mem.read_u32(val_obj.wrapping_add(schema::MAIN_PROP_FIGHT_PROP_OFF))
            {
                map.insert(main_prop_id, fight_prop);
            }
        });
        map
    }

    fn load_affix_table(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        global_static: u64,
        sbox: &SboxTable,
    ) -> HashMap<u32, (u32, f32)> {
        let mut map = HashMap::new();
        let Some(dict) = self
            .mem
            .read_u64(global_static.wrapping_add(schema::GSTATIC_AFFIX_EXCEL))
            .filter(|&addr| is_plausible_pointer(addr))
        else {
            return map;
        };
        let mem = self.mem;
        il2cpp.for_each_dict_entry(dict, MAX_EXCEL_ROWS, |layout, entry_addr| {
            let Some(affix_id) = mem.read_u32(entry_addr.wrapping_add(layout.key_off)) else {
                return;
            };
            let Some(val_obj) = mem.read_u64(entry_addr.wrapping_add(layout.val_off)) else {
                return;
            };
            let Some(fight_prop) = mem.read_u32(val_obj.wrapping_add(schema::AFFIX_FIGHT_PROP_OFF))
            else {
                return;
            };
            let Some(raw_val) = mem.read_u32(val_obj.wrapping_add(schema::AFFIX_PROP_VALUE_OFF))
            else {
                return;
            };
            map.insert(affix_id, (fight_prop, sbox.decode_f32(raw_val)));
        });
        map
    }

    fn load_skill_depot_table(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        global_static: u64,
        sbox: &SboxTable,
        mut diag: Option<&mut LiveDiagnostics>,
    ) -> HashMap<u32, SkillDepotConfig> {
        let mut map = HashMap::new();
        let Some(dict) = self
            .mem
            .read_u64(global_static.wrapping_add(schema::GSTATIC_SKILL_DEPOT_EXCEL))
            .filter(|&addr| is_plausible_pointer(addr))
        else {
            return map;
        };

        let mut rows = Vec::new();
        let mem = self.mem;
        il2cpp.for_each_dict_entry(dict, MAX_EXCEL_ROWS, |layout, entry_addr| {
            let Some(depot_id) = mem.read_u32(entry_addr.wrapping_add(layout.key_off)) else {
                return;
            };
            let Some(val_obj) = mem.read_u64(entry_addr.wrapping_add(layout.val_off)) else {
                return;
            };
            if is_plausible_pointer(val_obj) {
                rows.push((depot_id, val_obj));
            }
        });

        for (depot_id, val_obj) in rows {
            let energy_skill = self
                .mem
                .read_u32(val_obj.wrapping_add(schema::SKILL_DEPOT_ENERGY_SKILL_OFF))
                .map_or(0, |raw| sbox.decode_u32(raw));
            let mut arrays: [Vec<u32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
            for (slot, &off) in schema::SKILL_DEPOT_ARRAY_OFFS.iter().enumerate() {
                if let Some(arr_ptr) = self.mem.read_u64(val_obj.wrapping_add(off))
                    && let Some(raw_elems) = il2cpp.read_array_u32(arr_ptr, 16)
                {
                    arrays[slot] = raw_elems
                        .into_iter()
                        .map(|raw| sbox.decode_u32(raw))
                        .collect();
                }
            }
            if let Some(d) = diag.as_deref_mut()
                && matches!(depot_id, 702 | 3001 | 10601)
            {
                d.sample_skill_depots.push(format!(
                    "depot={depot_id} burst={energy_skill} +0x28={:?} +0x30={:?} +0x38={:?}",
                    arrays[0], arrays[1], arrays[2]
                ));
            }
            map.insert(
                depot_id,
                SkillDepotConfig {
                    energy_skill,
                    arrays,
                },
            );
        }
        map
    }

    fn load_avatar_config_table(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        global_static: u64,
    ) -> HashMap<u32, AvatarConfig> {
        let mut map = HashMap::new();
        let Some(dict) = self
            .mem
            .read_u64(global_static.wrapping_add(schema::GSTATIC_AVATAR_EXCEL))
            .filter(|&addr| is_plausible_pointer(addr))
        else {
            return map;
        };
        let mem = self.mem;
        il2cpp.for_each_dict_entry(dict, MAX_EXCEL_ROWS, |layout, entry_addr| {
            let Some(avatar_id) = mem.read_u32(entry_addr.wrapping_add(layout.key_off)) else {
                return;
            };
            let Some(val_obj) = mem.read_u64(entry_addr.wrapping_add(layout.val_off)) else {
                return;
            };
            if !is_plausible_pointer(val_obj) {
                return;
            }
            let icon_name = mem
                .read_u64(val_obj.wrapping_add(schema::AVATAR_CFG_ICON_NAME_OFF))
                .and_then(|ptr| mem.read_il2cpp_string(ptr));
            let name_hash = mem
                .read_u32(val_obj.wrapping_add(schema::AVATAR_CFG_NAME_HASH_OFF))
                .unwrap_or(0);
            map.insert(
                avatar_id,
                AvatarConfig {
                    icon_name,
                    name_hash,
                },
            );
        });
        map
    }

    fn load_reliquary_config_table(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        global_static: u64,
    ) -> HashMap<u32, u64> {
        let mut map = HashMap::new();
        let Some(dict) = self
            .mem
            .read_u64(global_static.wrapping_add(schema::GSTATIC_RELIQUARY_EXCEL))
            .filter(|&addr| is_plausible_pointer(addr))
        else {
            return map;
        };
        let mem = self.mem;
        il2cpp.for_each_dict_entry(dict, MAX_EXCEL_ROWS, |layout, entry_addr| {
            let Some(config_id) = mem.read_u32(entry_addr.wrapping_add(layout.key_off)) else {
                return;
            };
            let Some(val_obj) = mem.read_u64(entry_addr.wrapping_add(layout.val_off)) else {
                return;
            };
            if is_plausible_pointer(val_obj) {
                map.insert(config_id, val_obj);
            }
        });
        map
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Character enumeration combines runtime entity entries with already-loaded static Excel tables"
    )]
    fn read_characters(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        entity_module: u64,
        owned_avatar_set: &HashSet<u64>,
        u32_table: &SafeTable2D,
        f64_table: &SafeTable2D,
        skill_depot_map: &HashMap<u32, SkillDepotConfig>,
        avatar_cfg_map: &HashMap<u32, AvatarConfig>,
        nickname: Option<&str>,
        custom_names: &HashMap<u32, String>,
        mut diag: Option<&mut LiveDiagnostics>,
    ) -> (Vec<Character>, HashMap<u64, u64>) {
        let mut characters = Vec::new();
        let mut equip_to_avatar = HashMap::new();

        let Some(dict) = self
            .mem
            .read_u64(entity_module.wrapping_add(schema::ENTITY_MODULE_DICT_OFF))
            .filter(|&addr| is_plausible_pointer(addr))
        else {
            return (characters, equip_to_avatar);
        };

        let mut entries = Vec::new();
        let mem = self.mem;
        il2cpp.for_each_dict_entry(dict, MAX_ENTITIES, |layout, entry_addr| {
            let Some(guid) = mem.read_u64(entry_addr.wrapping_add(layout.key_off)) else {
                return;
            };
            let Some(obj) = mem.read_u64(entry_addr.wrapping_add(layout.val_off)) else {
                return;
            };
            if is_plausible_pointer(obj) {
                entries.push((guid, obj));
            }
        });

        for (key_guid, obj) in entries {
            if il2cpp.object_class_name(obj).as_deref() != Some(schema::CLASS_AVATAR_DATA) {
                continue;
            }
            if let Some(d) = diag.as_deref_mut() {
                d.raw_avatar_entities += 1;
            }

            let guid = self
                .mem
                .read_u64(obj.wrapping_add(schema::AVATAR_GUID_OFF))
                .filter(|&value| value != 0)
                .unwrap_or(key_guid);
            let config_id = self
                .mem
                .read_16(obj.wrapping_add(schema::AVATAR_CONFIG_ID_OFF))
                .and_then(|raw| u32_table.decode_safe_u32(raw))
                .unwrap_or(0);

            if !owned_avatar_set.is_empty() && !owned_avatar_set.contains(&guid) {
                if let Some(d) = diag.as_deref_mut() {
                    d.extra_avatar_entities.push((guid, config_id));
                }
                continue;
            }

            let skill_depot_id = self
                .mem
                .read_16(obj.wrapping_add(schema::AVATAR_SKILL_DEPOT_ID_OFF))
                .and_then(|raw| u32_table.decode_safe_u32(raw))
                .unwrap_or(0);
            let level = self
                .read_avatar_level(il2cpp, obj, u32_table, f64_table)
                .unwrap_or(1);
            let constellation = self.read_avatar_constellation(obj);
            let skill_levels = self.read_safe_u32_map(
                il2cpp,
                obj.wrapping_add(schema::AVATAR_SKILL_LEVEL_MAP_OFF),
                u32_table,
            );
            let (talents, all_found) =
                resolve_talents(skill_depot_id, &skill_levels, skill_depot_map);
            if !all_found && let Some(d) = diag.as_deref_mut() {
                let mut pairs: Vec<(u32, u32)> =
                    skill_levels.iter().map(|(&k, &v)| (k, v)).collect();
                pairs.sort_unstable();
                d.characters_missing_talents.push((config_id, pairs));
            }
            let name = resolve_avatar_name(config_id, avatar_cfg_map, nickname, custom_names);

            for equip_guid in self.read_u64_list_field(
                il2cpp,
                obj,
                schema::AVATAR_EQUIP_GUIDS_OFF,
                MAX_EQUIP_LIST,
            ) {
                if equip_guid != 0 {
                    equip_to_avatar.insert(equip_guid, guid);
                }
            }

            characters.push(Character {
                guid,
                config_id,
                name,
                level,
                constellation,
                talents,
            });
        }

        characters.sort_by_key(|character| character.guid);
        (characters, equip_to_avatar)
    }

    fn read_avatar_level(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        avatar_obj: u64,
        u32_table: &SafeTable2D,
        f64_table: &SafeTable2D,
    ) -> Option<u32> {
        let prop_map = self
            .mem
            .read_u64(avatar_obj.wrapping_add(schema::AVATAR_PROP_MAP_OFF))
            .filter(|&addr| is_plausible_pointer(addr))?;
        let mut found = None;
        let mem = self.mem;
        il2cpp.for_each_dict_entry(prop_map, 128, |layout, entry_addr| {
            if found.is_some() {
                return;
            }
            let Some(raw_key) = mem.read_16(entry_addr.wrapping_add(layout.key_off)) else {
                return;
            };
            if u32_table.decode_safe_u32(raw_key) != Some(schema::PROP_LEVEL_KEY) {
                return;
            }
            let Some(raw_val) = mem.read_16(entry_addr.wrapping_add(layout.val_off)) else {
                return;
            };
            if let Some(level_f64) = f64_table.decode_safe_f64(raw_val)
                && level_f64.is_finite()
                && (1.0..=120.0).contains(&level_f64)
            {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "Range check guarantees level_f64 is finite and within 1.0..=120.0"
                )]
                {
                    found = Some(level_f64.round() as u32);
                }
            }
        });
        found
    }

    fn read_avatar_constellation(&self, avatar_obj: u64) -> u32 {
        let Some(wrapper) = self
            .mem
            .read_u64(avatar_obj.wrapping_add(schema::AVATAR_TALENT_WRAPPER_OFF))
            .filter(|&addr| is_plausible_pointer(addr))
        else {
            return 0;
        };
        let Some(set_obj) = self
            .mem
            .read_u64(wrapper.wrapping_add(0x10))
            .filter(|&addr| is_plausible_pointer(addr))
        else {
            return 0;
        };
        self.mem
            .read_u32(set_obj.wrapping_add(0x28))
            .filter(|&count| count <= 6)
            .unwrap_or(0)
    }

    fn read_safe_u32_map(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        dict_field_addr: u64,
        safe_u32: &SafeTable2D,
    ) -> HashMap<u32, u32> {
        let mut map = HashMap::new();
        let Some(dict) = self
            .mem
            .read_u64(dict_field_addr)
            .filter(|&addr| is_plausible_pointer(addr))
        else {
            return map;
        };
        let mem = self.mem;
        il2cpp.for_each_dict_entry(dict, 64, |layout, entry_addr| {
            let Some(raw_k) = mem.read_16(entry_addr.wrapping_add(layout.key_off)) else {
                return;
            };
            let Some(raw_v) = mem.read_16(entry_addr.wrapping_add(layout.val_off)) else {
                return;
            };
            if let (Some(k), Some(v)) = (
                safe_u32.decode_safe_u32(raw_k),
                safe_u32.decode_safe_u32(raw_v),
            ) && k != 0
            {
                map.insert(k, v);
            }
        });
        map
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Artifact enumeration cross-references ItemModule entries against static configs and avatar equipment"
    )]
    fn read_artifacts(
        &self,
        il2cpp: &mut Il2CppInspector<'_, M>,
        item_module: u64,
        sbox: &SboxTable,
        native_resolver: &NativeClassResolver,
        main_prop_map: &HashMap<u32, u32>,
        affix_map: &HashMap<u32, (u32, f32)>,
        reliquary_cfg_map: &HashMap<u32, u64>,
        equip_to_avatar: &HashMap<u64, u64>,
        mut diag: Option<&mut LiveDiagnostics>,
    ) -> Vec<Artifact> {
        let mut artifacts = Vec::new();
        let Some(dict) = self
            .mem
            .read_u64(item_module.wrapping_add(schema::ITEM_MODULE_DICT_OFF))
            .filter(|&addr| is_plausible_pointer(addr))
        else {
            return artifacts;
        };

        let mut wrappers = Vec::new();
        let mem = self.mem;
        il2cpp.for_each_dict_entry(dict, MAX_ITEMS, |layout, entry_addr| {
            let Some(guid) = mem.read_u64(entry_addr.wrapping_add(layout.key_off)) else {
                return;
            };
            let Some(wrapper) = mem.read_u64(entry_addr.wrapping_add(layout.val_off)) else {
                return;
            };
            if is_plausible_pointer(wrapper) {
                wrappers.push((guid, wrapper));
            }
        });

        for (key_guid, wrapper) in wrappers {
            let Some(item_obj) = self
                .mem
                .read_u64(wrapper.wrapping_add(schema::ITEM_WRAPPER_INNER_OFF))
                .filter(|&addr| is_plausible_pointer(addr))
            else {
                continue;
            };
            if il2cpp.object_class_name(item_obj).as_deref() != Some(schema::CLASS_RELIQUARY_ITEM) {
                continue;
            }
            if let Some(d) = diag.as_deref_mut() {
                self.sample_reliquary_bools(item_obj, d);
            }
            if let Some(artifact) = self.read_one_artifact(
                key_guid,
                item_obj,
                sbox,
                native_resolver,
                main_prop_map,
                affix_map,
                reliquary_cfg_map,
                equip_to_avatar,
            ) {
                artifacts.push(artifact);
            }
        }

        artifacts.sort_by_key(|artifact| artifact.guid);
        artifacts
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Decodes one ReliquaryItem against pre-loaded config and equipment tables"
    )]
    fn read_one_artifact(
        &self,
        key_guid: u64,
        item_obj: u64,
        sbox: &SboxTable,
        native_resolver: &NativeClassResolver,
        main_prop_map: &HashMap<u32, u32>,
        affix_map: &HashMap<u32, (u32, f32)>,
        reliquary_cfg_map: &HashMap<u32, u64>,
        equip_to_avatar: &HashMap<u64, u64>,
    ) -> Option<Artifact> {
        let guid = self
            .mem
            .read_u64(item_obj.wrapping_add(schema::RELIQUARY_GUID_OFF))
            .filter(|&value| value != 0)
            .unwrap_or(key_guid);
        let config_id = self
            .mem
            .read_u32(item_obj.wrapping_add(schema::RELIQUARY_CONFIG_ID_OFF))
            .unwrap_or(0);

        let rel_cfg = self
            .mem
            .read_u64(item_obj.wrapping_add(schema::RELIQUARY_CFG_OFF))
            .filter(|&addr| is_plausible_pointer(addr))
            .or_else(|| {
                self.mem
                    .read_u64(item_obj.wrapping_add(schema::RELIQUARY_ITEM_CFG_FALLBACK_OFF))
                    .filter(|&addr| is_plausible_pointer(addr))
            })
            .or_else(|| reliquary_cfg_map.get(&config_id).copied())?;

        let (set_id, slot, rarity) = self.read_reliquary_cfg(rel_cfg, sbox, native_resolver)?;

        let rel_data = self
            .mem
            .read_u64(item_obj.wrapping_add(schema::RELIQUARY_DATA_OFF))
            .filter(|&addr| is_plausible_pointer(addr));

        let main_prop_id = rel_data
            .and_then(|data| {
                self.mem
                    .read_u32(data.wrapping_add(schema::REL_DATA_MAIN_PROP_ID_OFF))
            })
            .unwrap_or(10_001);
        let raw_level = rel_data
            .and_then(|data| {
                self.mem
                    .read_u32(data.wrapping_add(schema::REL_DATA_LEVEL_OFF))
            })
            .unwrap_or(1);
        let level = raw_level.saturating_sub(1);

        let main_stat = main_prop_map
            .get(&main_prop_id)
            .and_then(|&fp| schema::fight_prop_meta(fp).map(|(key, _)| key))
            .or_else(|| schema::main_prop_id_fallback_key(main_prop_id))
            .map_or_else(|| format!("main_{main_prop_id}"), str::to_owned);

        let sub_stats = rel_data
            .and_then(|data| {
                self.mem
                    .read_u64(data.wrapping_add(schema::REL_DATA_APPEND_PROPS_OFF))
            })
            .filter(|&addr| is_plausible_pointer(addr))
            .and_then(|list_ptr| read_repeated_field_u32(self.mem, list_ptr, MAX_APPEND_PROPS))
            .map_or_default(|ids| aggregate_sub_stats(&ids, affix_map));

        let locked = self
            .mem
            .read_u32(item_obj.wrapping_add(schema::RELIQUARY_LOCK_STATE_OFF))
            == Some(schema::RELIQUARY_LOCK_STATE_LOCKED);
        let equipped_by = equip_to_avatar.get(&guid).copied();
        let fingerprint = schema::artifact_fingerprint(
            guid, config_id, set_id, slot, level, rarity, &main_stat, &sub_stats, locked,
        );

        Some(Artifact {
            guid,
            config_id,
            set_id,
            slot,
            level,
            rarity,
            main_stat,
            sub_stats,
            equipped_by,
            locked,
            fingerprint,
        })
    }

    fn read_reliquary_cfg(
        &self,
        cfg_obj: u64,
        sbox: &SboxTable,
        native_resolver: &NativeClassResolver,
    ) -> Option<(u32, ArtifactSlot, u32)> {
        let managed = self
            .mem
            .read_u64(cfg_obj.wrapping_add(schema::REL_CFG_MANAGED_OFF))
            .unwrap_or(0);
        if is_plausible_pointer(managed) {
            let raw_rank = self
                .mem
                .read_u32(managed.wrapping_add(schema::REL_CFG_MANAGED_RANK_OFF))?;
            let equip_type = self
                .mem
                .read_u32(managed.wrapping_add(schema::REL_CFG_MANAGED_EQUIP_TYPE_OFF))?;
            let raw_set_id = self
                .mem
                .read_u32(managed.wrapping_add(schema::REL_CFG_MANAGED_SET_ID_OFF))?;
            let slot = schema::equip_type_to_slot(equip_type)?;
            return Some((sbox.decode_u32(raw_set_id), slot, sbox.decode_u32(raw_rank)));
        }

        let raw_handle = self
            .mem
            .read_u64(cfg_obj.wrapping_add(schema::REL_CFG_HANDLE_OFF))?;
        let native_buf = native_resolver.resolve_handle(self.mem, raw_handle)?;
        let raw_rank = self
            .mem
            .read_u32(native_buf.wrapping_add(schema::REL_CFG_NATIVE_RANK_OFF))?;
        let equip_type = self
            .mem
            .read_u32(native_buf.wrapping_add(schema::REL_CFG_NATIVE_EQUIP_TYPE_OFF))?;
        let raw_set_id = self
            .mem
            .read_u32(native_buf.wrapping_add(schema::REL_CFG_NATIVE_SET_ID_OFF))?;
        let slot = schema::equip_type_to_slot(equip_type)?;
        Some((sbox.decode_u32(raw_set_id), slot, sbox.decode_u32(raw_rank)))
    }

    fn sample_reliquary_bools(&self, item_obj: u64, diag: &mut LiveDiagnostics) {
        for off in [
            0x20_u64, 0x24, 0x28, 0x38, 0x40, 0x50, 0x58, 0x60, 0x68, 0x70, 0x74, 0x75, 0x76, 0x77,
            0x78, 0x79, 0x7A, 0x7B,
        ] {
            if let Some(byte) = self.mem.read_u8(item_obj.wrapping_add(off))
                && byte == 1
            {
                *diag
                    .reliquary_bool_counts
                    .entry(format!("item+0x{off:02X}"))
                    .or_insert(0) += 1;
            }
        }
        if let Some(rel_data) = self
            .mem
            .read_u64(item_obj.wrapping_add(schema::RELIQUARY_DATA_OFF))
            .filter(|&addr| is_plausible_pointer(addr))
        {
            for off in [
                0x20_u64, 0x24, 0x28, 0x2C, 0x30, 0x38, 0x3C, 0x44, 0x48, 0x4C, 0x50,
            ] {
                if let Some(byte) = self.mem.read_u8(rel_data.wrapping_add(off))
                    && byte == 1
                {
                    *diag
                        .reliquary_bool_counts
                        .entry(format!("relData+0x{off:02X}"))
                        .or_insert(0) += 1;
                }
            }
        }
    }
}

fn resolve_talents(
    skill_depot_id: u32,
    skill_levels: &HashMap<u32, u32>,
    skill_depot_map: &HashMap<u32, SkillDepotConfig>,
) -> (TalentLevels, bool) {
    // 1. Direct skillId lookup when a build exposes skillId-keyed maps.
    if let Some(depot) = skill_depot_map.get(&skill_depot_id) {
        let non_zero: Vec<u32> = depot.arrays[1]
            .iter()
            .copied()
            .filter(|&id| id != 0)
            .collect();
        if non_zero.len() >= 2
            && let (Some(&na), Some(&es), Some(&eb)) = (
                skill_levels.get(&non_zero[0]),
                skill_levels.get(&non_zero[1]),
                skill_levels.get(&depot.energy_skill),
            )
        {
            return (
                TalentLevels {
                    normal_attack: na,
                    elemental_skill: es,
                    elemental_burst: eb,
                },
                true,
            );
        }
    }

    // 2. CN 7.2.0 LOPOKBINJOP+0x1F8 stores `proudSkillGroupId -> level`, where
    //    active combat talents consistently use group suffixes `31` (Normal),
    //    `32` (Skill), and `39` (Burst). Prefer the prefix matching `depot / 100`.
    let depot_prefix = skill_depot_id / 100;
    let pick = |suffix: u32| -> Option<u32> {
        let exact = depot_prefix * 100 + suffix;
        if let Some(&level) = skill_levels.get(&exact) {
            return Some(level);
        }
        skill_levels
            .iter()
            .filter(|&(&group_id, _)| group_id % 100 == suffix)
            .min_by_key(|&(&group_id, _)| group_id)
            .map(|(_, &level)| level)
    };

    let na = pick(31);
    let es = pick(32);
    let eb = pick(39);
    let all_found = na.is_some() && es.is_some() && eb.is_some();
    (
        TalentLevels {
            normal_attack: na.unwrap_or(1),
            elemental_skill: es.unwrap_or(1),
            elemental_burst: eb.unwrap_or(1),
        },
        all_found,
    )
}

fn resolve_avatar_name(
    config_id: u32,
    avatar_cfg_map: &HashMap<u32, AvatarConfig>,
    nickname: Option<&str>,
    custom_names: &HashMap<u32, String>,
) -> String {
    if let Some(custom) = custom_names.get(&config_id) {
        return custom.clone();
    }
    if matches!(config_id, 10_000_005 | 10_000_007)
        && let Some(nick) = nickname
    {
        return nick.to_owned();
    }
    if let Some(cfg) = avatar_cfg_map.get(&config_id) {
        if let Some(icon) = cfg.icon_name.as_deref() {
            let stripped = icon.strip_prefix("UI_AvatarIcon_").unwrap_or(icon);
            if !stripped.is_empty() {
                return stripped.to_owned();
            }
        }
        if cfg.name_hash != 0 {
            return format!("Avatar#{config_id}");
        }
    }
    format!("Avatar#{config_id}")
}

/// Reads a protobuf `RepeatedField<u32>` directly (`_array` at `+0x10`, `_count` at `+0x18`),
/// matching `CJJDJJNDMEP.GetAppendPropMap` (`0x1502eb82a..0x1502eb8af`) regardless of class-name
/// obfuscation.
fn read_repeated_field_u32<M: MemoryReader>(
    mem: &M,
    list_obj: u64,
    max_len: usize,
) -> Option<Vec<u32>> {
    let raw_count = mem.read_i32(list_obj.checked_add(0x18)?)?;
    if raw_count <= 0 {
        return Some(Vec::new());
    }
    let items_arr = mem.read_u64(list_obj.checked_add(0x10)?)?;
    if !is_plausible_pointer(items_arr) {
        return Some(Vec::new());
    }
    let arr_len = usize::try_from(mem.read_u32(items_arr.checked_add(0x18)?)?).ok()?;
    let count = usize::try_from(raw_count).ok()?.min(arr_len).min(max_len);
    let mut raw = vec![0_u8; count.checked_mul(4)?];
    mem.read_bytes(items_arr.checked_add(0x20)?, &mut raw)?;
    Some(
        raw.as_chunks::<4>()
            .0
            .iter()
            .map(|&chunk| u32::from_le_bytes(chunk))
            .collect(),
    )
}

fn aggregate_sub_stats(
    append_prop_ids: &[u32],
    affix_map: &HashMap<u32, (u32, f32)>,
) -> Vec<String> {
    let mut totals: Vec<(u32, f64)> = Vec::new();
    for &affix_id in append_prop_ids {
        let Some(&(fight_prop, value)) = affix_map.get(&affix_id) else {
            continue;
        };
        if let Some((_, acc)) = totals.iter_mut().find(|(fp, _)| *fp == fight_prop) {
            *acc += f64::from(value);
        } else {
            totals.push((fight_prop, f64::from(value)));
        }
    }
    totals
        .into_iter()
        .map(|(fight_prop, sum)| schema::format_sub_stat(fight_prop, sum))
        .collect()
}

fn build_equipment_map(
    characters: &[Character],
    artifacts: &[Artifact],
) -> BTreeMap<u64, CharacterEquipment> {
    let mut map: BTreeMap<u64, Vec<EquippedArtifact>> = BTreeMap::new();
    for character in characters {
        map.entry(character.guid).or_default();
    }
    for artifact in artifacts {
        let Some(owner) = artifact.equipped_by else {
            continue;
        };
        map.entry(owner).or_default().push(EquippedArtifact {
            slot: artifact.slot,
            guid: artifact.guid,
            fingerprint: artifact.fingerprint.clone(),
        });
    }
    map.into_iter()
        .map(|(character_guid, mut equipped)| {
            equipped.sort_by_key(|item| (schema::slot_order(item.slot), item.guid));
            (
                character_guid,
                CharacterEquipment {
                    character_guid,
                    artifacts: equipped,
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakePeMemory {
        base: u64,
        timestamp: u32,
    }

    impl MemoryReader for FakePeMemory {
        fn read_bytes(&self, address: u64, out: &mut [u8]) -> Option<()> {
            let off = address.checked_sub(self.base)?;
            match (off, out.len()) {
                (0, 2) => out.copy_from_slice(&0x5A4D_u16.to_le_bytes()),
                (0x3C, 4) => out.copy_from_slice(&0x80_u32.to_le_bytes()),
                (0x80, 4) => out.copy_from_slice(&0x0000_4550_u32.to_le_bytes()),
                (0x88, 4) => out.copy_from_slice(&self.timestamp.to_le_bytes()),
                _ => return None,
            }
            Some(())
        }
    }

    #[test]
    fn live_reader_fails_closed_on_mismatched_pe_timestamp() {
        let mem = FakePeMemory {
            base: 0x0000_7FF7_0000_0000,
            timestamp: 0x1111_2222,
        };
        let reader = LiveReader::new(&mem, mem.base);
        let result = reader.read_snapshot();
        assert!(matches!(result, Err(SourceError::UnsupportedBuild(_))));
    }

    #[test]
    fn aggregate_sub_stats_preserves_order_and_sums_rolls() {
        let mut affix_map = HashMap::new();
        affix_map.insert(501_201, (20, 0.0272_f32));
        affix_map.insert(501_204, (20, 0.0389_f32));
        affix_map.insert(501_221, (22, 0.0544_f32));
        affix_map.insert(501_021, (2, 209.13_f32));

        let stats = aggregate_sub_stats(&[501_201, 501_221, 501_204, 501_021], &affix_map);
        assert_eq!(stats, vec!["critRate_:6.6%", "critDMG_:5.4%", "hp:209"]);
    }

    #[test]
    fn resolve_talents_maps_normal_skill_and_burst_from_depot() {
        let mut depots = HashMap::new();
        depots.insert(
            10601,
            SkillDepotConfig {
                energy_skill: 10639,
                arrays: [vec![], vec![10631, 10632, 0], vec![1061, 1062]],
            },
        );
        let mut levels = HashMap::new();
        levels.insert(10631, 1);
        levels.insert(10632, 10);
        levels.insert(10639, 10);
        levels.insert(10621, 1);

        let (talents, all_found) = resolve_talents(10601, &levels, &depots);
        assert!(all_found);
        assert_eq!(
            talents,
            TalentLevels {
                normal_attack: 1,
                elemental_skill: 10,
                elemental_burst: 10,
            }
        );

        // Also test proudSkillGroupId-keyed map (CN 7.2.0 runtime format).
        let mut proud_levels = HashMap::new();
        proud_levels.insert(10631, 1);
        proud_levels.insert(10632, 10);
        proud_levels.insert(10639, 10);
        proud_levels.insert(10621, 1);
        let (proud_talents, proud_found) = resolve_talents(10601, &proud_levels, &depots);
        assert!(proud_found);
        assert_eq!(
            proud_talents,
            TalentLevels {
                normal_attack: 1,
                elemental_skill: 10,
                elemental_burst: 10,
            }
        );
    }

    #[test]
    fn read_repeated_field_u32_reads_obfuscated_protobuf_array() {
        struct RepeatedMem {
            list: u64,
            arr: u64,
            values: [u32; 4],
        }
        impl MemoryReader for RepeatedMem {
            fn read_bytes(&self, address: u64, out: &mut [u8]) -> Option<()> {
                if address == self.list + 0x10 && out.len() == 8 {
                    out.copy_from_slice(&self.arr.to_le_bytes());
                    return Some(());
                }
                if address == self.list + 0x18 && out.len() == 4 {
                    out.copy_from_slice(&4_i32.to_le_bytes());
                    return Some(());
                }
                if address == self.arr + 0x18 && out.len() == 4 {
                    out.copy_from_slice(&8_u32.to_le_bytes());
                    return Some(());
                }
                if address == self.arr + 0x20 && out.len() == 16 {
                    for (i, val) in self.values.iter().enumerate() {
                        out[i * 4..i * 4 + 4].copy_from_slice(&val.to_le_bytes());
                    }
                    return Some(());
                }
                None
            }
        }
        let mem = RepeatedMem {
            list: 0x7_0001_0000,
            arr: 0x7_0002_0000,
            values: [501_201, 501_221, 501_204, 501_021],
        };
        assert_eq!(
            read_repeated_field_u32(&mem, mem.list, 16),
            Some(vec![501_201, 501_221, 501_204, 501_021])
        );
    }
}
