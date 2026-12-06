//! Minimal IL2CPP runtime metadata helpers for CN Genshin Impact 7.2.0.
//!
//! Because generic containers (`Dictionary<K,V>` and `List<T>`) randomize
//! field offsets per instantiation in 7.2.0, this module inspects the runtime
//! `Il2CppClass` field descriptors once per generic specialization and caches
//! the resolved layout.

use std::collections::HashMap;

use super::{
    memory::{MemoryReader, is_plausible_pointer},
    schema,
};

/// Resolved runtime layout of one `Dictionary<K, V>` generic specialization.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DictLayout {
    pub(crate) entries_off: u64,
    pub(crate) count_off: u64,
    pub(crate) stride: u64,
    pub(crate) hash_off: u64,
    pub(crate) key_off: u64,
    pub(crate) val_off: u64,
}

/// Resolved runtime layout of one `List<T>` generic specialization.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ListLayout {
    pub(crate) items_off: u64,
    pub(crate) size_off: u64,
}

/// One decoded `FieldInfo` entry from an `Il2CppClass`.
#[derive(Clone, Debug)]
pub(crate) struct FieldDesc {
    pub(crate) name: String,
    pub(crate) offset: u64,
    pub(crate) is_static: bool,
}

/// Caches IL2CPP class names and generic container layouts for one snapshot read.
pub(crate) struct Il2CppInspector<'a, M: MemoryReader> {
    mem: &'a M,
    pool_base: u64,
    class_names: HashMap<u64, String>,
    dict_layouts: HashMap<u64, DictLayout>,
    list_layouts: HashMap<u64, ListLayout>,
}

impl<'a, M: MemoryReader> Il2CppInspector<'a, M> {
    /// Initializes an inspector by double-dereferencing `YuanShen + RVA_POOL0`.
    pub(crate) fn new(mem: &'a M, module_base: u64) -> Option<Self> {
        let pool_ptr = mem.read_u64(module_base.checked_add(schema::RVA_POOL0)?)?;
        if !is_plausible_pointer(pool_ptr) {
            return None;
        }
        let pool_base = mem.read_u64(pool_ptr)?;
        if !is_plausible_pointer(pool_base) {
            return None;
        }
        Some(Self {
            mem,
            pool_base,
            class_names: HashMap::new(),
            dict_layouts: HashMap::new(),
            list_layouts: HashMap::new(),
        })
    }

    /// Returns the dereferenced `Il2CppClass` pool base address.
    pub(crate) const fn pool_base(&self) -> u64 {
        self.pool_base
    }

    /// Reads the unobfuscated ASCII class name from an `Il2CppClass*`.
    pub(crate) fn class_name(&mut self, klass: u64) -> Option<String> {
        if !is_plausible_pointer(klass) {
            return None;
        }
        if let Some(cached) = self.class_names.get(&klass) {
            return Some(cached.clone());
        }
        let name_ptr = self
            .mem
            .read_u64(klass.checked_add(schema::KLASS_NAME_OFF)?)?;
        let name = self.mem.read_c_string(name_ptr)?;
        self.class_names.insert(klass, name.clone());
        Some(name)
    }

    /// Reads the runtime class name of a managed heap object.
    pub(crate) fn object_class_name(&mut self, obj: u64) -> Option<String> {
        if !is_plausible_pointer(obj) {
            return None;
        }
        let klass = self.mem.read_u64(obj)?;
        self.class_name(klass)
    }

    /// Reads all decoded field descriptors belonging to `klass` (non-recursive).
    pub(crate) fn read_fields(&self, klass: u64) -> Option<Vec<FieldDesc>> {
        if !is_plausible_pointer(klass) {
            return None;
        }
        let type_def = self
            .mem
            .read_u64(klass.checked_add(schema::KLASS_TYPEDEF_OFF)?)?;
        let fields_ptr = self
            .mem
            .read_u64(klass.checked_add(schema::KLASS_FIELDS_OFF)?)?;
        if !is_plausible_pointer(type_def) || !is_plausible_pointer(fields_ptr) {
            return None;
        }
        let raw_count = self
            .mem
            .read_u16(type_def.checked_add(schema::TYPEDEF_FIELD_COUNT_OFF)?)?;
        let count = usize::from(raw_count.wrapping_add(schema::TYPEDEF_FIELD_COUNT_ADD));
        if count > 256 {
            return None;
        }
        let mut out = Vec::with_capacity(count);
        for index in 0..count {
            let field_addr = fields_ptr.checked_add((index as u64).checked_mul(0x20)?)?;
            let raw_name = self.mem.read_u64(field_addr)?;
            let name_ptr = raw_name ^ schema::FIELD_NAME_XOR;
            let Some(name) = self.mem.read_c_string(name_ptr) else {
                continue;
            };
            let raw_type = self.mem.read_u64(field_addr.checked_add(0x10)?)?;
            let type_ptr = raw_type.wrapping_add(schema::FIELD_TYPE_ADD);
            let flags = if is_plausible_pointer(type_ptr) {
                self.mem.read_u16(type_ptr.checked_add(8)?).unwrap_or(0)
            } else {
                0
            };
            if (flags & 0x0040) != 0 {
                continue;
            }
            let raw_off = self.mem.read_u32(field_addr.checked_add(0x18)?)?;
            let offset = u64::from(raw_off.wrapping_add(schema::FIELD_OFFSET_ADD) & 0x00FF_FFFF);
            out.push(FieldDesc {
                name,
                offset,
                is_static: (flags & 0x0010) != 0,
            });
        }
        Some(out)
    }

    /// Resolves and caches the runtime layout of a `Dictionary<K, V>` instance.
    pub(crate) fn dict_layout(&mut self, dict_obj: u64) -> Option<DictLayout> {
        if !is_plausible_pointer(dict_obj) {
            return None;
        }
        let klass = self.mem.read_u64(dict_obj)?;
        if let Some(&cached) = self.dict_layouts.get(&klass) {
            return Some(cached);
        }
        let resolved = self.inspect_dict_layout(dict_obj, klass)?;
        self.dict_layouts.insert(klass, resolved);
        Some(resolved)
    }

    fn inspect_dict_layout(&mut self, dict_obj: u64, klass: u64) -> Option<DictLayout> {
        let name = self.class_name(klass)?;
        if !name.starts_with("Dictionary`") {
            return None;
        }
        let fields = self.read_fields(klass)?;
        let entries_off = fields
            .iter()
            .find(|field| !field.is_static && field.name == "entries")?
            .offset;
        let count_off = fields
            .iter()
            .find(|field| !field.is_static && field.name == "count")?
            .offset;
        let entries_arr = self.mem.read_u64(dict_obj.checked_add(entries_off)?)?;
        if !is_plausible_pointer(entries_arr) {
            return None;
        }
        let arr_klass = self.mem.read_u64(entries_arr)?;
        let stride = u64::from(
            self.mem
                .read_u16(arr_klass.checked_add(schema::KLASS_ARRAY_ELEM_SIZE_OFF)?)?,
        );
        if !(12..=0x100).contains(&stride) {
            return None;
        }
        let elem_off = u64::from(
            self.mem
                .read_u32(arr_klass.checked_add(schema::KLASS_ELEM_CLASS_OFF)?)?,
        );
        let entry_klass = self.pool_base.checked_add(elem_off)?;
        let entry_fields = self.read_fields(entry_klass)?;

        let hash_off = entry_fields
            .iter()
            .find(|field| field.name == "hashCode")?
            .offset
            .checked_sub(0x10)?;
        let key_off = entry_fields
            .iter()
            .find(|field| field.name == "key")?
            .offset
            .checked_sub(0x10)?;
        let val_off = entry_fields
            .iter()
            .find(|field| field.name == "value")?
            .offset
            .checked_sub(0x10)?;

        Some(DictLayout {
            entries_off,
            count_off,
            stride,
            hash_off,
            key_off,
            val_off,
        })
    }

    /// Iterates every occupied entry `(entry_base_addr)` of a `Dictionary<K, V>`.
    pub(crate) fn for_each_dict_entry(
        &mut self,
        dict_obj: u64,
        max_entries: usize,
        mut visit: impl FnMut(&DictLayout, u64),
    ) -> Option<usize> {
        let layout = self.dict_layout(dict_obj)?;
        let raw_count = self.mem.read_i32(dict_obj.checked_add(layout.count_off)?)?;
        if raw_count <= 0 {
            return Some(0);
        }
        let entries_arr = self
            .mem
            .read_u64(dict_obj.checked_add(layout.entries_off)?)?;
        if !is_plausible_pointer(entries_arr) {
            return Some(0);
        }
        let arr_len = usize::try_from(self.mem.read_u32(entries_arr.checked_add(0x18)?)?).ok()?;
        let count = usize::try_from(raw_count)
            .ok()?
            .min(arr_len)
            .min(max_entries);
        let data_base = entries_arr.checked_add(0x20)?;
        let mut seen = 0_usize;
        for index in 0..count {
            let entry_addr = data_base.checked_add((index as u64).checked_mul(layout.stride)?)?;
            let Some(hash) = self.mem.read_i32(entry_addr.checked_add(layout.hash_off)?) else {
                continue;
            };
            if hash < 0 {
                continue;
            }
            visit(&layout, entry_addr);
            seen += 1;
        }
        Some(seen)
    }

    /// Resolves and caches the runtime layout of a `List<T>` instance.
    pub(crate) fn list_layout(&mut self, list_obj: u64) -> Option<ListLayout> {
        if !is_plausible_pointer(list_obj) {
            return None;
        }
        let klass = self.mem.read_u64(list_obj)?;
        if let Some(&cached) = self.list_layouts.get(&klass) {
            return Some(cached);
        }
        let resolved = self.inspect_list_layout(klass)?;
        self.list_layouts.insert(klass, resolved);
        Some(resolved)
    }

    fn inspect_list_layout(&mut self, klass: u64) -> Option<ListLayout> {
        let name = self.class_name(klass)?;
        if name.starts_with("RepeatedField`") {
            return Some(ListLayout {
                items_off: 0x10,
                size_off: 0x18,
            });
        }
        if !name.starts_with("List`") {
            return None;
        }
        let fields = self.read_fields(klass)?;
        let items_off = fields
            .iter()
            .find(|field| !field.is_static && field.name == "_items")?
            .offset;
        let size_off = fields
            .iter()
            .find(|field| !field.is_static && field.name == "_size")?
            .offset;
        Some(ListLayout {
            items_off,
            size_off,
        })
    }

    /// Reads a `List<u64>` into a `Vec<u64>`.
    pub(crate) fn read_list_u64(&mut self, list_obj: u64, max_len: usize) -> Option<Vec<u64>> {
        let layout = self.list_layout(list_obj)?;
        let raw_size = self.mem.read_i32(list_obj.checked_add(layout.size_off)?)?;
        if raw_size <= 0 {
            return Some(Vec::new());
        }
        let items_arr = self.mem.read_u64(list_obj.checked_add(layout.items_off)?)?;
        if !is_plausible_pointer(items_arr) {
            return Some(Vec::new());
        }
        let arr_len = usize::try_from(self.mem.read_u32(items_arr.checked_add(0x18)?)?).ok()?;
        let size = usize::try_from(raw_size).ok()?.min(arr_len).min(max_len);
        let mut raw = vec![0_u8; size.checked_mul(8)?];
        self.mem
            .read_bytes(items_arr.checked_add(0x20)?, &mut raw)?;
        Some(
            raw.as_chunks::<8>()
                .0
                .iter()
                .map(|&chunk| u64::from_le_bytes(chunk))
                .collect(),
        )
    }

    /// Reads a 1D `u32[]` / `COJIPHBKKGB[]` IL2CPP array into a `Vec<u32>`.
    pub(crate) fn read_array_u32(&self, arr_obj: u64, max_len: usize) -> Option<Vec<u32>> {
        if !is_plausible_pointer(arr_obj) {
            return None;
        }
        let arr_len = usize::try_from(self.mem.read_u32(arr_obj.checked_add(0x18)?)?).ok()?;
        let len = arr_len.min(max_len);
        if len == 0 {
            return Some(Vec::new());
        }
        let mut raw = vec![0_u8; len.checked_mul(4)?];
        self.mem.read_bytes(arr_obj.checked_add(0x20)?, &mut raw)?;
        Some(
            raw.as_chunks::<4>()
                .0
                .iter()
                .map(|&chunk| u32::from_le_bytes(chunk))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct PoolStubMemory {
        base: u64,
        pool_ptr: u64,
        pool_base: u64,
    }

    impl MemoryReader for PoolStubMemory {
        fn read_bytes(&self, address: u64, out: &mut [u8]) -> Option<()> {
            if out.len() != 8 {
                return None;
            }
            if address == self.base + schema::RVA_POOL0 {
                out.copy_from_slice(&self.pool_ptr.to_le_bytes());
                return Some(());
            }
            if address == self.pool_ptr {
                out.copy_from_slice(&self.pool_base.to_le_bytes());
                return Some(());
            }
            None
        }
    }

    #[test]
    fn inspector_double_dereferences_pool0_pointer() {
        let mem = PoolStubMemory {
            base: 0x0000_7FF7_E0DD_0000,
            pool_ptr: 0x0000_01D4_0000_1000,
            pool_base: 0x0000_0500_0000_0000,
        };
        let inspector =
            Il2CppInspector::new(&mem, mem.base).unwrap_or_else(|| panic!("初始化失败"));
        assert_eq!(inspector.pool_base(), mem.pool_base);
    }
}
