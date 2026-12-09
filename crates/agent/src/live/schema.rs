//! Build-pinned CN Genshin Impact 7.2.0 offsets, enum mappings, and fingerprints.
//!
//! Every offset in this file is pinned to `YuanShen.exe` PE `TimeDateStamp`
//! `0x6AD886FB` (CN official build `7.2.0`). Unsupported builds fail closed
//! before reading game memory.

use genshin_go_proxy_protocol::ArtifactSlot;

/// Expected client `game_version` string for this pinned schema.
pub(crate) const PINNED_GAME_BUILD: &str = "7.2.0";

/// Expected PE COFF `TimeDateStamp` of `YuanShen.exe` for CN `7.2.0`.
pub(crate) const PINNED_PE_TIMESTAMP: u32 = 0x6AD8_86FB;

// --- YuanShen.exe global RVAs ---

/// Pointer to the managed static reference table (`globalStatic`).
pub(crate) const RVA_GLOBAL_STATIC: u64 = 0x0586_B600;
/// Base pointer used by negative-handle `NativeClass` objects.
pub(crate) const RVA_NATIVE_NEG_BASE: u64 = 0x0586_E970;
/// 32-bit XOR key for `COJIPHBKKGB` / `EBGBPCMHIGK` S-box decoding.
pub(crate) const RVA_SBOX_XOR_KEY: u64 = 0x0587_2D30;
/// Base pointer for IL2CPP type-info pool (`pool0`).
pub(crate) const RVA_POOL0: u64 = 0x05BC_8AD0;
/// Pointer to the runtime type-info definition table used to resolve classes by name.
pub(crate) const RVA_TYPE_DEF_TABLE: u64 = 0x05BC_8F18;
/// Pointer to the runtime type-info array (`tbl1 + 8`, stride `0x20`, class at `+0x18`).
#[cfg(all(test, target_os = "windows"))]
pub(crate) const RVA_TYPE_INFO_TABLE: u64 = 0x05BC_8AD8;
/// Pointer to the full runtime type-info table (`metaTbl`, one class pointer per slot).
#[cfg(all(test, target_os = "windows"))]
pub(crate) const RVA_META_TABLE: u64 = 0x05BC_8F10;
/// Pointer to the runtime metadata registration block holding the type count.
#[cfg(all(test, target_os = "windows"))]
pub(crate) const RVA_META_REGISTRATION: u64 = 0x05BC_8EE0;
/// Offset inside the metadata registration block holding the encoded type count.
#[cfg(all(test, target_os = "windows"))]
pub(crate) const META_REG_COUNT_OFF: u64 = 0x8C;
/// Constant added to the encoded runtime type count for this build.
#[cfg(all(test, target_os = "windows"))]
pub(crate) const META_TYPE_COUNT_ADD: u32 = 0xCE67_355C;
/// Number of slots in the runtime type-info definition table for this build.
pub(crate) const TYPE_DEF_TABLE_LEN: usize = 89_746;

// --- IL2CPP metadata layout constants (7.2.0) ---

pub(crate) const KLASS_TYPEDEF_OFF: u64 = 0x58;
pub(crate) const KLASS_FIELDS_OFF: u64 = 0x60;
pub(crate) const KLASS_NAME_OFF: u64 = 0x70;
pub(crate) const KLASS_METHODS_OFF: u64 = 0x98;
pub(crate) const KLASS_ELEM_CLASS_OFF: u64 = 0xAC;
pub(crate) const KLASS_ARRAY_ELEM_SIZE_OFF: u64 = 0xB8;
pub(crate) const KLASS_METHOD_COUNT_OFF: u64 = 0xC2;
pub(crate) const TYPEDEF_FIELD_COUNT_OFF: u64 = 0x38;
pub(crate) const TYPEDEF_FIELD_COUNT_ADD: u16 = 0x3664;
pub(crate) const FIELD_NAME_XOR: u64 = 0x5775_22FA_3015_CD48;
pub(crate) const FIELD_TYPE_ADD: u64 = 0xDFD7_E210_ED01_BA90;
pub(crate) const FIELD_OFFSET_ADD: u32 = 0x002D_A7B1;
/// Offset of `MethodInfo::methodPointer` inside the decoded method descriptor.
pub(crate) const METHOD_POINTER_OFF: u64 = 0x08;
/// Offset of the runtime method definition pointer inside `MethodInfo`.
pub(crate) const METHOD_DEF_OFF: u64 = 0x30;
/// Offset of the encoded method name inside the runtime method definition.
pub(crate) const METHOD_DEF_NAME_OFF: u64 = 0x08;
/// Addition constant used by the build to encode 7.2.0 method names.
pub(crate) const METHOD_NAME_ADD: u64 = 0xBAC0_97F3_8964_2A26;

// --- globalStatic table offsets ---

/// `SingletonManager` root object.
pub(crate) const GSTATIC_SINGLETON_MANAGER: u64 = 0x8D30;
/// Positive-handle `NativeClass` pool array.
pub(crate) const GSTATIC_NATIVE_POOLS: u64 = 0x8D50;
/// `SafeUInt32` (`AEGLMBIBKNP`) 16x256 byte lookup table.
pub(crate) const GSTATIC_SAFE_U32_TABLE: u64 = 0xBED0;
/// `ExcelConfig` 2048-byte S-box table.
pub(crate) const GSTATIC_SBOX_TABLE: u64 = 0xE970;
/// `ReliquaryMainPropExcelConfig` (`Dictionary<u32, GFNGIPIELED>`).
pub(crate) const GSTATIC_MAIN_PROP_EXCEL: u64 = 0x179D0;
/// `AvatarSkillDepotExcelConfig` (`Dictionary<u32, ALFCDOBDDFP>`).
pub(crate) const GSTATIC_SKILL_DEPOT_EXCEL: u64 = 0x212B8;
/// `ReliquaryAffixExcelConfig` (`Dictionary<u32, EAOCGDKLIKF>`).
pub(crate) const GSTATIC_AFFIX_EXCEL: u64 = 0x259A0;
/// `TextMap` resolver delegate (`Func<u32, String>`).
pub(crate) const GSTATIC_TEXTMAP_DELEGATE: u64 = 0x2BBF8;
/// `AvatarExcelConfig` (`Dictionary<u32, AACNDFCFICH>`).
pub(crate) const GSTATIC_AVATAR_EXCEL: u64 = 0x30870;
/// `SafeDouble` (`PDJIPANHEGJ`) 16x256 byte lookup table.
pub(crate) const GSTATIC_SAFE_F64_TABLE: u64 = 0x31E60;
/// `ReliquaryExcelConfig` (`Dictionary<u32, DFHAIDJGOEG>`).
pub(crate) const GSTATIC_RELIQUARY_EXCEL: u64 = 0x35470;

// --- SingletonManager & Module offsets ---

pub(crate) const SINGLETON_MGR_DICT_OFF: u64 = 0x10;

pub(crate) const SINGLETON_PLAYER_MODULE: &str = "HBIJFOJIFAH";
pub(crate) const SINGLETON_TEAM_MODULE: &str = "NGCHJLOGLKJ";
pub(crate) const SINGLETON_ENTITY_MODULE: &str = "PIDAHDPFKBG";
pub(crate) const SINGLETON_ITEM_MODULE: &str = "HDAGEENEGPJ";

/// `HBIJFOJIFAH` (`PlayerModule`) fields.
pub(crate) const PLAYER_MODULE_DATA_OFF: u64 = 0x180;
pub(crate) const PLAYER_MODULE_SCENE_ID_OFF: u64 = 0x1D0;
pub(crate) const PLAYER_MODULE_UID_OFF: u64 = 0x1D8;

/// `HOMIEDIPBBJ` (`PlayerData`) fields.
pub(crate) const PLAYER_DATA_CUSTOM_NAMES_OFF: u64 = 0x40;
pub(crate) const PLAYER_DATA_NICKNAME_OFF: u64 = 0x70;
pub(crate) const PLAYER_DATA_UID_OFF: u64 = 0x168;

/// `NGCHJLOGLKJ` (`TeamModule`) fields.
pub(crate) const TEAM_MODULE_ACTIVE_TEAM_OFF: u64 = 0x10;
pub(crate) const TEAM_MODULE_OWNED_AVATARS_OFF: u64 = 0xC8;

/// `PIDAHDPFKBG` (`EntityModule`) fields.
pub(crate) const ENTITY_MODULE_DICT_OFF: u64 = 0x10;
pub(crate) const CLASS_AVATAR_DATA: &str = "LOPOKBINJOP";

/// `LOPOKBINJOP` (`AvatarData`) fields.
pub(crate) const AVATAR_PROP_MAP_OFF: u64 = 0x18;
pub(crate) const AVATAR_GUID_OFF: u64 = 0x38;
pub(crate) const AVATAR_EQUIP_GUIDS_OFF: u64 = 0x68;
pub(crate) const AVATAR_TALENT_WRAPPER_OFF: u64 = 0x1C0;
pub(crate) const AVATAR_SKILL_LEVEL_MAP_OFF: u64 = 0x1F8;
pub(crate) const AVATAR_CONFIG_ID_OFF: u64 = 0x250;
pub(crate) const AVATAR_SKILL_DEPOT_ID_OFF: u64 = 0x2B8;
/// `PROP_LEVEL` key inside `EntityData.propMap`.
pub(crate) const PROP_LEVEL_KEY: u32 = 4001;

/// `HDAGEENEGPJ` (`ItemModule`) fields.
pub(crate) const ITEM_MODULE_DICT_OFF: u64 = 0x68;
pub(crate) const ITEM_WRAPPER_INNER_OFF: u64 = 0x10;
pub(crate) const CLASS_RELIQUARY_ITEM: &str = "CJJDJJNDMEP";

/// `CJJDJJNDMEP` (`ReliquaryItem`) fields.
pub(crate) const RELIQUARY_CONFIG_ID_OFF: u64 = 0x10;
pub(crate) const RELIQUARY_GUID_OFF: u64 = 0x18;
pub(crate) const RELIQUARY_ITEM_CFG_FALLBACK_OFF: u64 = 0x30;
/// Lock state enum copied from protobuf `Equip.is_locked` (`1 = unlocked, 2 = locked`).
pub(crate) const RELIQUARY_LOCK_STATE_OFF: u64 = 0x38;
pub(crate) const RELIQUARY_LOCK_STATE_LOCKED: u32 = 2;
pub(crate) const RELIQUARY_DATA_OFF: u64 = 0x48;
pub(crate) const RELIQUARY_CFG_OFF: u64 = 0x80;

/// Protobuf `Reliquary` (`*(item + 0x48)`) fields.
pub(crate) const REL_DATA_APPEND_PROPS_OFF: u64 = 0x18;
pub(crate) const REL_DATA_MAIN_PROP_ID_OFF: u64 = 0x34;
pub(crate) const REL_DATA_LEVEL_OFF: u64 = 0x40;

/// `DFHAIDJGOEG` (`ReliquaryExcelConfig`) managed & native field offsets.
pub(crate) const REL_CFG_HANDLE_OFF: u64 = 0x08;
pub(crate) const REL_CFG_MANAGED_OFF: u64 = 0x20;
pub(crate) const REL_CFG_MANAGED_RANK_OFF: u64 = 0x78;
pub(crate) const REL_CFG_MANAGED_EQUIP_TYPE_OFF: u64 = 0x7C;
pub(crate) const REL_CFG_MANAGED_SET_ID_OFF: u64 = 0x88;
pub(crate) const REL_CFG_NATIVE_RANK_OFF: u64 = 0x39;
pub(crate) const REL_CFG_NATIVE_EQUIP_TYPE_OFF: u64 = 0x45;
pub(crate) const REL_CFG_NATIVE_SET_ID_OFF: u64 = 0x49;

/// `GFNGIPIELED` (`ReliquaryMainPropExcelConfig`) fields.
pub(crate) const MAIN_PROP_FIGHT_PROP_OFF: u64 = 0x10;

/// `EAOCGDKLIKF` (`ReliquaryAffixExcelConfig`) fields.
pub(crate) const AFFIX_PROP_VALUE_OFF: u64 = 0x1C;
pub(crate) const AFFIX_FIGHT_PROP_OFF: u64 = 0x20;

/// `AACNDFCFICH` (`AvatarExcelConfig`) fields.
pub(crate) const AVATAR_CFG_ICON_NAME_OFF: u64 = 0xC8;
pub(crate) const AVATAR_CFG_NAME_HASH_OFF: u64 = 0x174;

/// `ALFCDOBDDFP` (`AvatarSkillDepotExcelConfig`) fields.
pub(crate) const SKILL_DEPOT_ARRAY_OFFS: [u64; 3] = [0x28, 0x30, 0x38];
pub(crate) const SKILL_DEPOT_ENERGY_SKILL_OFF: u64 = 0x6C;

/// Maps client `EquipType` enum values to [`ArtifactSlot`].
pub(crate) const fn equip_type_to_slot(equip_type: u32) -> Option<ArtifactSlot> {
    match equip_type {
        1 => Some(ArtifactSlot::Flower),
        2 => Some(ArtifactSlot::Plume),
        3 => Some(ArtifactSlot::Sands),
        4 => Some(ArtifactSlot::Goblet),
        5 => Some(ArtifactSlot::Circlet),
        _ => None,
    }
}

/// Canonical sort rank for five-piece artifact slots.
pub(crate) const fn slot_order(slot: ArtifactSlot) -> u8 {
    match slot {
        ArtifactSlot::Flower => 0,
        ArtifactSlot::Plume => 1,
        ArtifactSlot::Sands => 2,
        ArtifactSlot::Goblet => 3,
        ArtifactSlot::Circlet => 4,
    }
}

/// Maps `FightPropType` enum values to GOOD stat keys and whether the value is a percentage.
pub(crate) const fn fight_prop_meta(fight_prop: u32) -> Option<(&'static str, bool)> {
    match fight_prop {
        2 => Some(("hp", false)),
        3 => Some(("hp_", true)),
        5 => Some(("atk", false)),
        6 => Some(("atk_", true)),
        8 => Some(("def", false)),
        9 => Some(("def_", true)),
        20 => Some(("critRate_", true)),
        22 => Some(("critDMG_", true)),
        23 => Some(("enerRech_", true)),
        26 => Some(("heal_", true)),
        28 => Some(("eleMas", false)),
        30 => Some(("physical_dmg_", true)),
        40 => Some(("pyro_dmg_", true)),
        41 => Some(("electro_dmg_", true)),
        42 => Some(("hydro_dmg_", true)),
        43 => Some(("dendro_dmg_", true)),
        44 => Some(("anemo_dmg_", true)),
        45 => Some(("geo_dmg_", true)),
        46 => Some(("cryo_dmg_", true)),
        _ => None,
    }
}

/// Fallback mapping from `ReliquaryMainPropExcelConfig` ID to GOOD stat key.
pub(crate) const fn main_prop_id_fallback_key(id: u32) -> Option<&'static str> {
    match id {
        10_001 | 13_001 | 14_001 | 15_001 => Some("hp"),
        10_002 | 13_002 | 15_002 | 10_980 | 30_980 | 50_980 => Some("hp_"),
        10_003 | 12_001 | 13_003 | 15_003 => Some("atk"),
        10_004 | 13_004 | 15_004 | 10_990 | 30_990 | 50_990 => Some("atk_"),
        10_005 | 13_005 | 15_005 => Some("def"),
        10_006 | 13_006 | 15_006 | 10_970 | 30_970 | 50_970 => Some("def_"),
        10_007 | 10_960 => Some("enerRech_"),
        10_008 | 13_010 | 15_007 | 10_950 | 30_930 | 50_880 => Some("eleMas"),
        13_007 | 30_960 => Some("critRate_"),
        13_008 | 30_950 => Some("critDMG_"),
        13_009 | 30_940 => Some("heal_"),
        15_008 | 50_960 => Some("pyro_dmg_"),
        15_009 | 50_950 => Some("electro_dmg_"),
        15_010 | 50_940 => Some("cryo_dmg_"),
        15_011 | 50_930 => Some("hydro_dmg_"),
        15_012 | 50_920 => Some("anemo_dmg_"),
        15_013 | 50_910 => Some("geo_dmg_"),
        15_014 | 50_900 => Some("dendro_dmg_"),
        15_015 | 50_890 => Some("physical_dmg_"),
        _ => None,
    }
}

/// Formats one aggregated sub-stat entry deterministically (`"critRate_:10.5%"` or `"hp:299"`).
pub(crate) fn format_sub_stat(fight_prop: u32, sum: f64) -> String {
    match fight_prop_meta(fight_prop) {
        Some((key, true)) => format!("{key}:{:.1}%", sum * 100.0),
        Some((key, false)) => format!("{key}:{:.0}", sum.round()),
        None => format!("prop_{fight_prop}:{sum:.4}"),
    }
}

/// Computes a deterministic SHA-256 hex fingerprint for one artifact instance.
///
/// The fingerprint covers every mutable and immutable instance field except
/// `equipped_by`, so equipping/unequipping preserves identity while enhancing,
/// rolling new sub-stats, or toggling lock produces a distinct fingerprint.
#[expect(
    clippy::too_many_arguments,
    reason = "Fingerprint explicitly hashes every individual artifact attribute"
)]
pub(crate) fn artifact_fingerprint(
    guid: u64,
    config_id: u32,
    set_id: u32,
    slot: ArtifactSlot,
    level: u32,
    rarity: u32,
    main_stat: &str,
    sub_stats: &[String],
    locked: bool,
) -> String {
    let mut payload = Vec::with_capacity(128);
    payload.extend_from_slice(b"genshin-go:artifact:v1:");
    payload.extend_from_slice(&guid.to_le_bytes());
    payload.extend_from_slice(&config_id.to_le_bytes());
    payload.extend_from_slice(&set_id.to_le_bytes());
    payload.push(slot_order(slot));
    payload.extend_from_slice(&level.to_le_bytes());
    payload.extend_from_slice(&rarity.to_le_bytes());
    payload.push(u8::from(locked));
    payload.extend_from_slice(main_stat.as_bytes());
    payload.push(0);
    for stat in sub_stats {
        payload.extend_from_slice(stat.as_bytes());
        payload.push(0);
    }
    encode_hex(&sha256(&payload))
}

fn encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

/// FIPS 180-4 SHA-256 round constants.
const SHA256_K: [u32; 64] = [
    0x428A_2F98,
    0x7137_4491,
    0xB5C0_FBCF,
    0xE9B5_DBA5,
    0x3956_C25B,
    0x59F1_11F1,
    0x923F_82A4,
    0xAB1C_5ED5,
    0xD807_AA98,
    0x1283_5B01,
    0x2431_85BE,
    0x550C_7DC3,
    0x72BE_5D74,
    0x80DE_B1FE,
    0x9BDC_06A7,
    0xC19B_F174,
    0xE49B_69C1,
    0xEFBE_4786,
    0x0FC1_9DC6,
    0x240C_A1CC,
    0x2DE9_2C6F,
    0x4A74_84AA,
    0x5CB0_A9DC,
    0x76F9_88DA,
    0x983E_5152,
    0xA831_C66D,
    0xB003_27C8,
    0xBF59_7FC7,
    0xC6E0_0BF3,
    0xD5A7_9147,
    0x06CA_6351,
    0x1429_2967,
    0x27B7_0A85,
    0x2E1B_2138,
    0x4D2C_6DFC,
    0x5338_0D13,
    0x650A_7354,
    0x766A_0ABB,
    0x81C2_C92E,
    0x9272_2C85,
    0xA2BF_E8A1,
    0xA81A_664B,
    0xC24B_8B70,
    0xC76C_51A3,
    0xD192_E819,
    0xD699_0624,
    0xF40E_3585,
    0x106A_A070,
    0x19A4_C116,
    0x1E37_6C08,
    0x2748_774C,
    0x34B0_BCB5,
    0x391C_0CB3,
    0x4ED8_AA4A,
    0x5B9C_CA4F,
    0x682E_6FF3,
    0x748F_82EE,
    0x78A5_636F,
    0x84C8_7814,
    0x8CC7_0208,
    0x90BE_FFFA,
    0xA450_6CEB,
    0xBEF9_A3F7,
    0xC671_78F2,
];

/// Pure-Rust FIPS 180-4 SHA-256 so `agent` needs no extra crate dependencies.
fn sha256(message: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6A09_E667,
        0xBB67_AE85,
        0x3C6E_F372,
        0xA54F_F53A,
        0x510E_527F,
        0x9B05_688C,
        0x1F83_D9AB,
        0x5BE0_CD19,
    ];

    let bit_len = (message.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(message.len() + 72);
    padded.extend_from_slice(message);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut schedule = [0_u32; 64];
        for (i, &word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            schedule[i] = u32::from_be_bytes(word);
        }
        for i in 16..64 {
            let s0 = schedule[i - 15].rotate_right(7)
                ^ schedule[i - 15].rotate_right(18)
                ^ (schedule[i - 15] >> 3);
            let s1 = schedule[i - 2].rotate_right(17)
                ^ schedule[i - 2].rotate_right(19)
                ^ (schedule[i - 2] >> 10);
            schedule[i] = schedule[i - 16]
                .wrapping_add(s0)
                .wrapping_add(schedule[i - 7])
                .wrapping_add(s1);
        }

        let [
            mut v0,
            mut v1,
            mut v2,
            mut v3,
            mut v4,
            mut v5,
            mut v6,
            mut v7,
        ] = state;
        for i in 0..64 {
            let s1 = v4.rotate_right(6) ^ v4.rotate_right(11) ^ v4.rotate_right(25);
            let ch = (v4 & v5) ^ ((!v4) & v6);
            let temp1 = v7
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(schedule[i]);
            let s0 = v0.rotate_right(2) ^ v0.rotate_right(13) ^ v0.rotate_right(22);
            let maj = (v0 & v1) ^ (v0 & v2) ^ (v1 & v2);
            let temp2 = s0.wrapping_add(maj);

            v7 = v6;
            v6 = v5;
            v5 = v4;
            v4 = v3.wrapping_add(temp1);
            v3 = v2;
            v2 = v1;
            v1 = v0;
            v0 = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(v0);
        state[1] = state[1].wrapping_add(v1);
        state[2] = state[2].wrapping_add(v2);
        state[3] = state[3].wrapping_add(v3);
        state[4] = state[4].wrapping_add(v4);
        state[5] = state[5].wrapping_add(v5);
        state[6] = state[6].wrapping_add(v6);
        state[7] = state[7].wrapping_add(v7);
    }

    let mut out = [0_u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_standard_test_vector() {
        let digest = sha256(b"abc");
        assert_eq!(
            encode_hex(&digest),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn artifact_fingerprint_is_stable_and_detects_mutations() {
        let sub = vec!["critRate_:10.5%".to_owned(), "critDMG_:21.0%".to_owned()];
        let fp1 = artifact_fingerprint(
            42,
            38543,
            15038,
            ArtifactSlot::Goblet,
            20,
            5,
            "pyro_dmg_",
            &sub,
            true,
        );
        let fp2 = artifact_fingerprint(
            42,
            38543,
            15038,
            ArtifactSlot::Goblet,
            20,
            5,
            "pyro_dmg_",
            &sub,
            true,
        );
        let fp_unlocked = artifact_fingerprint(
            42,
            38543,
            15038,
            ArtifactSlot::Goblet,
            20,
            5,
            "pyro_dmg_",
            &sub,
            false,
        );
        assert_eq!(fp1.len(), 64);
        assert_eq!(fp1, fp2);
        assert_ne!(fp1, fp_unlocked);
    }

    #[test]
    fn fight_prop_and_slot_mappings_cover_standard_artifacts() {
        assert_eq!(equip_type_to_slot(1), Some(ArtifactSlot::Flower));
        assert_eq!(equip_type_to_slot(5), Some(ArtifactSlot::Circlet));
        assert_eq!(equip_type_to_slot(99), None);
        assert_eq!(format_sub_stat(20, 0.0272), "critRate_:2.7%");
        assert_eq!(format_sub_stat(22, 0.0544), "critDMG_:5.4%");
        assert_eq!(format_sub_stat(2, 298.75), "hp:299");
        assert_eq!(format_sub_stat(28, 23.31), "eleMas:23");
    }

    fn parse_hex_u64(value: &serde_json::Value, path: &str) -> u64 {
        let Some(raw) = value.as_str() else {
            panic!("profile field {path} must be a hex string");
        };
        let stripped = raw.trim_start_matches("0x").trim_start_matches("0X");
        match u64::from_str_radix(stripped, 16) {
            Ok(parsed) => parsed,
            Err(error) => panic!("profile field {path} has invalid hex '{raw}': {error}"),
        }
    }

    fn assert_hex_table(section: &serde_json::Value, prefix: &str, entries: &[(&str, u64)]) {
        for &(key, expected) in entries {
            assert_eq!(
                parse_hex_u64(&section[key], &format!("{prefix}.{key}")),
                expected
            );
        }
    }

    #[test]
    fn pinned_offsets_match_profile_and_allowlist() {
        assert!(
            genshin_go_proxy_protocol::SUPPORTED_GAME_BUILDS.contains(&PINNED_GAME_BUILD),
            "PINNED_GAME_BUILD ({PINNED_GAME_BUILD}) must appear in SUPPORTED_GAME_BUILDS"
        );

        let profile: serde_json::Value = match serde_json::from_str(include_str!(
            "../../../../scripts/game-offsets.profile.json"
        )) {
            Ok(parsed) => parsed,
            Err(error) => panic!("scripts/game-offsets.profile.json must be valid JSON: {error}"),
        };

        assert_eq!(profile["version"].as_str(), Some(PINNED_GAME_BUILD));
        assert_eq!(
            parse_hex_u64(&profile["peTimestamp"], "peTimestamp"),
            u64::from(PINNED_PE_TIMESTAMP)
        );
        assert_hex_table(
            &profile["rvAs"],
            "rvAs",
            &[
                ("globalStatic", RVA_GLOBAL_STATIC),
                ("nativeNegBase", RVA_NATIVE_NEG_BASE),
                ("sboxXorKey", RVA_SBOX_XOR_KEY),
                ("pool0", RVA_POOL0),
            ],
        );
        assert_hex_table(
            &profile["globalStaticOffsets"],
            "globalStaticOffsets",
            &[
                ("singletonManager", GSTATIC_SINGLETON_MANAGER),
                ("nativePools", GSTATIC_NATIVE_POOLS),
                ("safeU32Table", GSTATIC_SAFE_U32_TABLE),
                ("sboxTable", GSTATIC_SBOX_TABLE),
                ("mainPropExcel", GSTATIC_MAIN_PROP_EXCEL),
                ("skillDepotExcel", GSTATIC_SKILL_DEPOT_EXCEL),
                ("affixExcel", GSTATIC_AFFIX_EXCEL),
                ("textMapDelegate", GSTATIC_TEXTMAP_DELEGATE),
                ("avatarExcel", GSTATIC_AVATAR_EXCEL),
                ("safeF64Table", GSTATIC_SAFE_F64_TABLE),
                ("reliquaryExcel", GSTATIC_RELIQUARY_EXCEL),
            ],
        );
        assert_hex_table(
            &profile["il2cpp"],
            "il2cpp",
            &[
                ("klassTypedef", KLASS_TYPEDEF_OFF),
                ("klassFields", KLASS_FIELDS_OFF),
                ("klassName", KLASS_NAME_OFF),
                ("klassElemClass", KLASS_ELEM_CLASS_OFF),
                ("klassArrayElemSize", KLASS_ARRAY_ELEM_SIZE_OFF),
                ("typedefFieldCount", TYPEDEF_FIELD_COUNT_OFF),
                ("typedefFieldCountAdd", u64::from(TYPEDEF_FIELD_COUNT_ADD)),
                ("fieldNameXor", FIELD_NAME_XOR),
                ("fieldTypeAdd", FIELD_TYPE_ADD),
                ("fieldOffsetAdd", u64::from(FIELD_OFFSET_ADD)),
            ],
        );
        assert_hex_table(
            &profile["singletons"],
            "singletons",
            &[("managerDict", SINGLETON_MGR_DICT_OFF)],
        );
        assert_eq!(
            profile["singletons"]["player"].as_str(),
            Some(SINGLETON_PLAYER_MODULE)
        );
        assert_eq!(
            profile["singletons"]["team"].as_str(),
            Some(SINGLETON_TEAM_MODULE)
        );
        assert_eq!(
            profile["singletons"]["entity"].as_str(),
            Some(SINGLETON_ENTITY_MODULE)
        );
        assert_eq!(
            profile["singletons"]["item"].as_str(),
            Some(SINGLETON_ITEM_MODULE)
        );
        assert_hex_table(
            &profile["entityModule"],
            "entityModule",
            &[("dict", ENTITY_MODULE_DICT_OFF)],
        );
        assert_eq!(
            profile["entityModule"]["avatarClass"].as_str(),
            Some(CLASS_AVATAR_DATA)
        );
        assert_hex_table(
            &profile["itemModule"],
            "itemModule",
            &[
                ("dict", ITEM_MODULE_DICT_OFF),
                ("wrapperInner", ITEM_WRAPPER_INNER_OFF),
            ],
        );
        assert_eq!(
            profile["itemModule"]["reliquaryClass"].as_str(),
            Some(CLASS_RELIQUARY_ITEM)
        );
    }
}
