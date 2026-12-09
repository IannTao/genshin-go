//! Value decoders for CN Genshin Impact 7.2.0 obfuscated client structures.
//!
//! Covers all four runtime-verified encodings:
//! - [`SboxTable`]: `COJIPHBKKGB` (`u32`) and `EBGBPCMHIGK` (`f32`) `ExcelConfig` values.
//! - [`SafeUInt32Table`]: `AEGLMBIBKNP` 16-byte self-checksumming `u32`.
//! - [`SafeDoubleTable`]: `PDJIPANHEGJ` 16-byte self-checksumming `f64`.
//! - [`NativeClassResolver`]: negative-handle and positive-handle `NativeClass` payloads.

use super::{
    memory::{MemoryReader, is_plausible_pointer},
    schema,
};

/// 2048-byte S-box table and global XOR key for `ExcelConfig` fields.
pub(crate) struct SboxTable {
    table: Vec<u8>,
    xor_key: u32,
}

impl SboxTable {
    /// Loads the S-box table from `global_static + GSTATIC_SBOX_TABLE` and XOR key.
    pub(crate) fn load<M: MemoryReader>(
        mem: &M,
        module_base: u64,
        global_static: u64,
    ) -> Option<Self> {
        let table_obj = mem.read_u64(global_static.checked_add(schema::GSTATIC_SBOX_TABLE)?)?;
        if !is_plausible_pointer(table_obj) {
            return None;
        }
        let mut table = vec![0_u8; 2048];
        mem.read_bytes(table_obj.checked_add(0x20)?, &mut table)?;
        let xor_key = mem.read_u32(module_base.checked_add(schema::RVA_SBOX_XOR_KEY)?)?;
        Some(Self { table, xor_key })
    }

    /// Creates a table directly from raw bytes for unit tests.
    #[cfg(test)]
    pub(crate) fn from_raw(table: Vec<u8>, xor_key: u32) -> Option<Self> {
        (table.len() == 2048).then_some(Self { table, xor_key })
    }

    /// Decodes one `COJIPHBKKGB` obfuscated `u32`.
    pub(crate) fn decode_u32(&self, raw: u32) -> u32 {
        let xored = raw ^ self.xor_key;
        let b3 = u32::from(self.table[0x400 | ((xored >> 24) as usize & 0xFF)]);
        let b2 = u32::from(self.table[0x500 | ((xored >> 16) as usize & 0xFF)]);
        let b1 = u32::from(self.table[0x600 | ((xored >> 8) as usize & 0xFF)]);
        let b0 = u32::from(self.table[0x700 | (xored as usize & 0xFF)]);
        (b3 << 24) | (b2 << 16) | (b1 << 8) | b0
    }

    /// Decodes one `EBGBPCMHIGK` obfuscated `f32`.
    pub(crate) fn decode_f32(&self, raw: u32) -> f32 {
        f32::from_bits(self.decode_u32(raw))
    }
}

/// 16x256 lookup table shared by `SafeUInt32` (`AEGLMBIBKNP`) and `SafeDouble` (`PDJIPANHEGJ`).
pub(crate) struct SafeTable2D {
    flat: Vec<u8>,
}

impl SafeTable2D {
    /// Loads a 16x256 2D byte array at `global_static + gstatic_offset`.
    pub(crate) fn load<M: MemoryReader>(
        mem: &M,
        global_static: u64,
        gstatic_offset: u64,
    ) -> Option<Self> {
        let table_obj = mem.read_u64(global_static.checked_add(gstatic_offset)?)?;
        if !is_plausible_pointer(table_obj) {
            return None;
        }
        let bounds = mem.read_u64(table_obj.checked_add(0x10)?)?;
        if !is_plausible_pointer(bounds) {
            return None;
        }
        let rows = mem.read_u32(bounds)?;
        let cols = mem.read_u32(bounds.checked_add(0x10)?)?;
        if rows != 16 || cols != 256 {
            return None;
        }
        let mut flat = vec![0_u8; 16 * 256];
        mem.read_bytes(table_obj.checked_add(0x20)?, &mut flat)?;
        Some(Self { flat })
    }

    /// Creates a table directly from raw 4096-byte data for unit tests.
    #[cfg(test)]
    pub(crate) fn from_raw(flat: Vec<u8>) -> Option<Self> {
        (flat.len() == 16 * 256).then_some(Self { flat })
    }

    fn lookup(&self, row: usize, col: u8) -> u8 {
        self.flat[(row << 8) | usize::from(col)]
    }

    /// Decodes one 16-byte `AEGLMBIBKNP` (`SafeUInt32`) with checksum verification.
    pub(crate) fn decode_safe_u32(&self, raw: [u8; 16]) -> Option<u32> {
        if raw.iter().all(|&byte| byte == 0) {
            return Some(0);
        }
        let mut k1 = [0_u8; 4];
        for (i, slot) in k1.iter_mut().enumerate() {
            *slot = self.lookup(8 + i, raw[i]);
        }
        let k1_val = i32::from_le_bytes(k1);
        let rot = k1_val % 12;

        let mut k2 = [0_u8; 4];
        let mut v1 = [0_u8; 4];
        let mut v2 = [0_u8; 4];
        for i in 0..4 {
            let idx = i32::try_from(i).ok()?;
            let c0 = wrap_mod12(rot + idx);
            let c1 = wrap_mod12(rot + idx + 4);
            let c2 = wrap_mod12(rot + idx + 8);
            k2[i] = self.lookup(8 + i, raw[4 + c0]);
            v1[i] = self.lookup(8 + i, raw[4 + c1]);
            v2[i] = self.lookup(8 + i, raw[4 + c2]);
        }

        let value = u32::from_le_bytes(k1) ^ u32::from_le_bytes(v1);
        let expected = u32::from_le_bytes(k2) ^ value;
        if expected == u32::from_le_bytes(v2) {
            Some(value)
        } else {
            None
        }
    }

    /// Decodes one 16-byte `PDJIPANHEGJ` (`SafeDouble`) with checksum verification.
    pub(crate) fn decode_safe_f64(&self, raw: [u8; 16]) -> Option<f64> {
        if raw.iter().all(|&byte| byte == 0) {
            return Some(0.0);
        }
        let mut key_bytes = [0_u8; 4];
        for (i, slot) in key_bytes.iter_mut().enumerate() {
            *slot = self.lookup(8 + i, raw[i]);
        }
        let key_i32 = i32::from_le_bytes(key_bytes);
        let rot = key_i32 % 12;

        let mut payload = [0_u8; 8];
        for (i, slot) in payload.iter_mut().enumerate() {
            let idx = i32::try_from(i).ok()?;
            let c = wrap_mod12(rot + idx);
            *slot = self.lookup(8 + i, raw[4 + c]);
        }

        let mut chk = [0_u8; 4];
        for (i, slot) in chk.iter_mut().enumerate() {
            let idx = i32::try_from(i).ok()?;
            let c = wrap_mod12(rot + 8 + idx);
            *slot = self.lookup(8 + i, raw[4 + c]);
        }

        #[expect(
            clippy::cast_sign_loss,
            reason = "Sign-extending key_i32 to i64 before reinterpreting as u64 matches the client movslq instruction"
        )]
        let k64 = i64::from(key_i32) as u64;
        let mask = (k64 << 32).wrapping_add(k64);
        let bits = u64::from_le_bytes(payload) ^ mask;
        let lo = (bits & 0xFFFF_FFFF) as u32;
        let hi = (bits >> 32) as u32;
        let expected_chk = lo ^ u32::from_le_bytes(key_bytes) ^ hi;
        if expected_chk == u32::from_le_bytes(chk) {
            Some(f64::from_bits(bits))
        } else {
            None
        }
    }
}

fn wrap_mod12(value: i32) -> usize {
    let mut rem = value % 12;
    if rem < 0 {
        rem += 12;
    }
    usize::try_from(rem).unwrap_or(0)
}

/// Resolves `NativeClass` backing buffers for `ExcelConfig` records such as `DFHAIDJGOEG`.
pub(crate) struct NativeClassResolver {
    negative_base: u64,
    positive_pools: u64,
}

impl NativeClassResolver {
    /// Loads the native base pointer and optional positive-handle pool array.
    pub(crate) fn load<M: MemoryReader>(
        mem: &M,
        module_base: u64,
        global_static: u64,
    ) -> Option<Self> {
        let negative_base = mem.read_u64(module_base.checked_add(schema::RVA_NATIVE_NEG_BASE)?)?;
        let positive_pools = mem
            .read_u64(global_static.checked_add(schema::GSTATIC_NATIVE_POOLS)?)
            .unwrap_or(0);
        Some(Self {
            negative_base,
            positive_pools,
        })
    }

    /// Creates a resolver with explicit base addresses for unit tests.
    #[cfg(test)]
    pub(crate) const fn from_raw(negative_base: u64, positive_pools: u64) -> Self {
        Self {
            negative_base,
            positive_pools,
        }
    }

    /// Computes the native buffer address from one masked 64-bit `NativeClass` handle.
    pub(crate) fn resolve_handle<M: MemoryReader>(&self, mem: &M, raw_handle: u64) -> Option<u64> {
        let handle = raw_handle & !0xFF_u64;
        if handle == 0 {
            return None;
        }
        if (handle >> 63) != 0 {
            if !is_plausible_pointer(self.negative_base) {
                return None;
            }
            let delta = (handle >> 8) & 0x003F_FFFF_FFFF_FFFF;
            let signed_delta = if ((handle >> 62) & 1) != 0 {
                delta.wrapping_neg()
            } else {
                delta
            };
            let addr = self.negative_base.wrapping_add(signed_delta);
            return is_plausible_pointer(addr).then_some(addr);
        }

        if !is_plausible_pointer(self.positive_pools) {
            return None;
        }
        let pool_idx = (handle >> 58) & 0x3F;
        let block_idx = (handle >> 37) & 0x001F_FFFF;
        let byte_off = (handle >> 8) & 0x1FFF_FFFF;

        let pools_len = u64::from(mem.read_u32(self.positive_pools.checked_add(0x18)?)?);
        if pool_idx >= pools_len {
            return None;
        }
        let pool = mem.read_u64(
            self.positive_pools
                .checked_add(0x20)?
                .checked_add(pool_idx.checked_mul(8)?)?,
        )?;
        let chunk_tbl = mem.read_u64(pool.checked_add(0x40)?)?;
        let outer = mem.read_u64(chunk_tbl.checked_add(0x10)?)?;
        let outer_idx = block_idx >> 8;
        if outer_idx >= u64::from(mem.read_u32(outer.checked_add(0x18)?)?) {
            return None;
        }
        let inner = mem.read_u64(
            outer
                .checked_add(0x20)?
                .checked_add(outer_idx.checked_mul(8)?)?,
        )?;
        let inner_idx = block_idx & 0xFF;
        if inner_idx >= u64::from(mem.read_u32(inner.checked_add(0x18)?)?) {
            return None;
        }
        let block = mem.read_u64(
            inner
                .checked_add(0x20)?
                .checked_add(inner_idx.checked_mul(8)?)?,
        )?;
        let byte_arr = mem.read_u64(block.checked_add(0x10)?)?;
        let addr = byte_arr.checked_add(0x20)?.checked_add(byte_off)?;
        is_plausible_pointer(addr).then_some(addr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct EmptyMemory;
    impl MemoryReader for EmptyMemory {
        fn read_bytes(&self, _address: u64, _out: &mut [u8]) -> Option<()> {
            None
        }
    }

    fn identity_safe_table() -> SafeTable2D {
        let mut flat = vec![0_u8; 16 * 256];
        for row in 0..16 {
            for col in 0..256 {
                flat[(row << 8) | col] = u8::try_from(col).unwrap_or(0);
            }
        }
        SafeTable2D::from_raw(flat).unwrap_or_else(|| panic!("构造测试表失败"))
    }

    fn encode_safe_u32_identity(k1: u32, k2: u32, value: u32) -> [u8; 16] {
        let mut raw = [0_u8; 16];
        let k1_b = k1.to_le_bytes();
        let k2_b = k2.to_le_bytes();
        let v1_b = (value ^ k1).to_le_bytes();
        let v2_b = (value ^ k2).to_le_bytes();
        raw[..4].copy_from_slice(&k1_b);
        #[expect(
            clippy::cast_possible_wrap,
            reason = "Test helper mirrors client i32 cast"
        )]
        let rot = (k1 as i32) % 12;
        for i in 0..4 {
            let idx = i32::try_from(i).unwrap_or(0);
            raw[4 + wrap_mod12(rot + idx)] = k2_b[i];
            raw[4 + wrap_mod12(rot + idx + 4)] = v1_b[i];
            raw[4 + wrap_mod12(rot + idx + 8)] = v2_b[i];
        }
        raw
    }

    fn encode_safe_f64_identity(key_i32: i32, value: f64) -> [u8; 16] {
        let mut raw = [0_u8; 16];
        let key_bytes = key_i32.to_le_bytes();
        raw[..4].copy_from_slice(&key_bytes);
        #[expect(
            clippy::cast_sign_loss,
            reason = "Test helper mirrors client sign extension"
        )]
        let k64 = i64::from(key_i32) as u64;
        let mask = (k64 << 32).wrapping_add(k64);
        let bits = value.to_bits();
        let payload = (bits ^ mask).to_le_bytes();
        let chk =
            (((bits & 0xFFFF_FFFF) as u32) ^ u32::from_le_bytes(key_bytes) ^ ((bits >> 32) as u32))
                .to_le_bytes();
        let rot = key_i32 % 12;
        for (i, &byte) in payload.iter().enumerate() {
            let idx = i32::try_from(i).unwrap_or(0);
            raw[4 + wrap_mod12(rot + idx)] = byte;
        }
        for (i, &byte) in chk.iter().enumerate() {
            let idx = i32::try_from(i).unwrap_or(0);
            raw[4 + wrap_mod12(rot + 8 + idx)] = byte;
        }
        raw
    }

    #[test]
    fn sbox_decodes_u32_and_f32() {
        let mut table = vec![0_u8; 2048];
        for lane in 0..4 {
            for b in 0..256 {
                table[0x400 + lane * 0x100 + b] = u8::try_from(b ^ 0x5A).unwrap_or(0);
            }
        }
        let sbox =
            SboxTable::from_raw(table, 0x328F_C119).unwrap_or_else(|| panic!("构造 Sbox 失败"));
        let expected = 501_201_u32;
        let raw = expected ^ 0x5A5A_5A5A ^ 0x328F_C119;
        assert_eq!(sbox.decode_u32(raw), expected);

        let expected_f32 = 0.0272_f32;
        let raw_f32 = expected_f32.to_bits() ^ 0x5A5A_5A5A ^ 0x328F_C119;
        assert!((sbox.decode_f32(raw_f32) - expected_f32).abs() < 1e-7);
    }

    #[test]
    fn safe_u32_roundtrip_and_checksum_rejection() {
        let table = identity_safe_table();
        assert_eq!(table.decode_safe_u32([0; 16]), Some(0));

        // Positive and negative signed keys exercise both rotation branches.
        for &(k1, k2, value) in &[
            (0x1234_5678, 0xCAFE_BABE, 10_000_106),
            (0xFEDC_BA98, 0x0102_0304, 702),
            (0x8000_0001, 0x7FFF_FFFF, 4001),
        ] {
            let mut raw = encode_safe_u32_identity(k1, k2, value);
            assert_eq!(table.decode_safe_u32(raw), Some(value));
            raw[7] ^= 1;
            assert_eq!(table.decode_safe_u32(raw), None);
        }
    }

    #[test]
    fn safe_f64_roundtrip_and_checksum_rejection() {
        let table = identity_safe_table();
        assert_eq!(table.decode_safe_f64([0; 16]), Some(0.0));

        for &(key, value) in &[
            (123_456_789_i32, 90.0_f64),
            (-987_654_321_i32, 80.0_f64),
            (-1_i32, 1.0_f64),
        ] {
            let mut raw = encode_safe_f64_identity(key, value);
            let decoded = table
                .decode_safe_f64(raw)
                .unwrap_or_else(|| panic!("SafeDouble 解码失败"));
            assert!((decoded - value).abs() < 1e-12);
            raw[9] ^= 1;
            assert_eq!(table.decode_safe_f64(raw), None);
        }
    }

    #[test]
    fn native_class_negative_handle_resolves_signed_delta() {
        let resolver = NativeClassResolver::from_raw(0x0000_0200_0010_0000, 0);
        // Bit 63 set, bit 62 clear -> positive delta +0x1234.
        let pos_handle = (1_u64 << 63) | (0x1234_u64 << 8) | 0x42;
        assert_eq!(
            resolver.resolve_handle(&EmptyMemory, pos_handle),
            Some(0x0000_0200_0010_1234)
        );
        // Bit 63 set, bit 62 set -> negative delta -0x1000.
        let neg_handle = (1_u64 << 63) | (1_u64 << 62) | (0x1000_u64 << 8) | 0x11;
        assert_eq!(
            resolver.resolve_handle(&EmptyMemory, neg_handle),
            Some(0x0000_0200_000F_F000)
        );
    }
}
