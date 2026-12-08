//! Fault-safe, strictly read-only memory reading abstractions.
//!
//! All reads go through [`MemoryReader::read_bytes`]. On Windows,
//! [`CurrentProcessMemory`] uses `ReadProcessMemory(GetCurrentProcess(), ...)`
//! so stale or unmapped pointers return `None` instead of raising an access
//! violation inside the game process. [`ExternalProcessMemory`] opens an
//! existing process strictly with `PROCESS_VM_READ | PROCESS_QUERY_INFORMATION`
//! for zero-injection read-only verification.

#[cfg(target_os = "windows")]
use std::ffi::c_void;

/// Maximum UTF-16 code units read from one IL2CPP string.
const MAX_IL2CPP_STRING_LEN: usize = 256;

/// Maximum ASCII bytes read from one IL2CPP metadata C string.
const MAX_C_STRING_LEN: usize = 128;

/// Strictly read-only byte reader over a 64-bit address space.
pub(crate) trait MemoryReader {
    /// Reads `out.len()` bytes starting at `address`.
    ///
    /// Returns `None` if `address` is null or any byte in the range cannot be
    /// read cleanly.
    fn read_bytes(&self, address: u64, out: &mut [u8]) -> Option<()>;

    /// Reads an unsigned 8-bit integer at `address`.
    fn read_u8(&self, address: u64) -> Option<u8> {
        let mut buf = [0_u8; 1];
        self.read_bytes(address, &mut buf)?;
        Some(buf[0])
    }

    /// Reads a little-endian `u16` at `address`.
    fn read_u16(&self, address: u64) -> Option<u16> {
        let mut buf = [0_u8; 2];
        self.read_bytes(address, &mut buf)?;
        Some(u16::from_le_bytes(buf))
    }

    /// Reads a little-endian `u32` at `address`.
    fn read_u32(&self, address: u64) -> Option<u32> {
        let mut buf = [0_u8; 4];
        self.read_bytes(address, &mut buf)?;
        Some(u32::from_le_bytes(buf))
    }

    /// Reads a little-endian `i32` at `address`.
    fn read_i32(&self, address: u64) -> Option<i32> {
        let mut buf = [0_u8; 4];
        self.read_bytes(address, &mut buf)?;
        Some(i32::from_le_bytes(buf))
    }

    /// Reads a little-endian `u64` at `address`.
    fn read_u64(&self, address: u64) -> Option<u64> {
        let mut buf = [0_u8; 8];
        self.read_bytes(address, &mut buf)?;
        Some(u64::from_le_bytes(buf))
    }

    /// Reads a 16-byte array at `address`.
    fn read_16(&self, address: u64) -> Option<[u8; 16]> {
        let mut buf = [0_u8; 16];
        self.read_bytes(address, &mut buf)?;
        Some(buf)
    }

    /// Reads a NUL-terminated UTF-8/ASCII C string starting at `address`.
    ///
    /// Reads in page-aligned chunks so strings near the end of a 4 KiB page do
    /// not fail with `ERROR_PARTIAL_COPY`.
    fn read_c_string(&self, address: u64) -> Option<String> {
        if !is_plausible_pointer(address) {
            return None;
        }
        let mut out = Vec::with_capacity(32);
        let mut cursor = address;
        while out.len() < MAX_C_STRING_LEN {
            let page_rem = usize::try_from(0x1000_u64 - (cursor & 0x0FFF_u64)).ok()?;
            let step = page_rem.min(MAX_C_STRING_LEN - out.len()).min(32);
            let mut chunk = [0_u8; 32];
            self.read_bytes(cursor, &mut chunk[..step])?;
            if let Some(nul) = chunk[..step].iter().position(|&byte| byte == 0) {
                out.extend_from_slice(&chunk[..nul]);
                return std::str::from_utf8(&out).ok().map(str::to_owned);
            }
            out.extend_from_slice(&chunk[..step]);
            cursor = cursor.checked_add(u64::try_from(step).ok()?)?;
        }
        None
    }

    /// Reads a managed IL2CPP `System.String` (`length` at `+0x10`, UTF-16 at `+0x14`).
    fn read_il2cpp_string(&self, address: u64) -> Option<String> {
        if !is_plausible_pointer(address) {
            return None;
        }
        let raw_len = self.read_i32(address.checked_add(0x10)?)?;
        if raw_len < 0 {
            return None;
        }
        let len = usize::try_from(raw_len).ok()?;
        if len > MAX_IL2CPP_STRING_LEN {
            return None;
        }
        if len == 0 {
            return Some(String::new());
        }
        let mut bytes = vec![0_u8; len.checked_mul(2)?];
        self.read_bytes(address.checked_add(0x14)?, &mut bytes)?;
        let utf16: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect();
        String::from_utf16(&utf16).ok()
    }

    /// Reads the COFF `TimeDateStamp` from the PE header at `module_base`.
    fn read_pe_timestamp(&self, module_base: u64) -> Option<u32> {
        if self.read_u16(module_base)? != 0x5A4D {
            return None;
        }
        let pe_offset = u64::from(self.read_u32(module_base.checked_add(0x3C)?)?);
        let pe_header = module_base.checked_add(pe_offset)?;
        if self.read_u32(pe_header)? != 0x0000_4550 {
            return None;
        }
        self.read_u32(pe_header.checked_add(8)?)
    }
}

/// Checks whether an integer looks like a user-mode x64 pointer.
pub(crate) const fn is_plausible_pointer(address: u64) -> bool {
    address >= 0x0001_0000 && address <= 0x0000_7FFF_FFFF_FFFF
}

/// Fault-safe reader against the current process (`YuanShen.exe` when injected).
#[cfg(target_os = "windows")]
pub(crate) struct CurrentProcessMemory {
    module_base: u64,
}

#[cfg(target_os = "windows")]
impl CurrentProcessMemory {
    /// Resolves the current main executable base address without modifying process state.
    pub(crate) fn open() -> Option<Self> {
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;

        #[expect(
            unsafe_code,
            reason = "Queries the main executable image base address via GetModuleHandleW(None)"
        )]
        let module = unsafe { GetModuleHandleW(None) }.ok()?;
        let base = module.0 as usize as u64;
        if !is_plausible_pointer(base) {
            return None;
        }
        Some(Self { module_base: base })
    }

    /// Returns the loaded `YuanShen.exe` base address.
    pub(crate) const fn module_base(&self) -> u64 {
        self.module_base
    }
}

#[cfg(target_os = "windows")]
impl MemoryReader for CurrentProcessMemory {
    fn read_bytes(&self, address: u64, out: &mut [u8]) -> Option<()> {
        use windows::Win32::System::{
            Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess,
        };

        if out.is_empty() {
            return Some(());
        }
        if !is_plausible_pointer(address) {
            return None;
        }
        let mut read = 0_usize;
        #[expect(
            unsafe_code,
            reason = "Uses ReadProcessMemory on GetCurrentProcess for fault-safe read-only inspection"
        )]
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                usize::try_from(address).ok()? as *const c_void,
                out.as_mut_ptr().cast::<c_void>(),
                out.len(),
                Some(&raw mut read),
            )
        };
        if ok.is_ok() && read == out.len() {
            Some(())
        } else {
            None
        }
    }
}

/// Strictly read-only external reader used for zero-injection verification.
#[cfg(all(test, target_os = "windows"))]
pub(crate) struct ExternalProcessMemory {
    handle: windows::Win32::Foundation::HANDLE,
    module_base: u64,
}

#[cfg(all(test, target_os = "windows"))]
impl ExternalProcessMemory {
    /// Opens an existing process with read-only permissions and resolves `YuanShen.exe` base.
    pub(crate) fn open(pid: u32) -> Result<Self, String> {
        use windows::Win32::{
            Foundation::CloseHandle,
            System::{
                Diagnostics::ToolHelp::{
                    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW,
                    TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32,
                },
                Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ},
            },
        };

        #[expect(
            unsafe_code,
            reason = "Opens the target process strictly with PROCESS_VM_READ | PROCESS_QUERY_INFORMATION"
        )]
        let handle =
            unsafe { OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, false, pid) }
                .map_err(|error| format!("无法以只读方式打开进程 {pid}：{error}"))?;

        #[expect(
            unsafe_code,
            reason = "Enumerates loaded modules of the target process via CreateToolhelp32Snapshot"
        )]
        let snapshot =
            unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) }
                .map_err(|error| {
                    #[expect(unsafe_code, reason = "Closes the process handle on snapshot failure")]
                    let _ = unsafe { CloseHandle(handle) };
                    format!("无法枚举进程 {pid} 模块：{error}")
                })?;

        let mut entry = MODULEENTRY32W {
            dwSize: u32::try_from(std::mem::size_of::<MODULEENTRY32W>()).unwrap_or_default(),
            ..Default::default()
        };
        let mut found_base = None;
        #[expect(
            unsafe_code,
            reason = "Iterates MODULEENTRY32W records returned by ToolHelp"
        )]
        if unsafe { Module32FirstW(snapshot, &raw mut entry) }.is_ok() {
            loop {
                let name_len = entry
                    .szModule
                    .iter()
                    .position(|&ch| ch == 0)
                    .unwrap_or(entry.szModule.len());
                let name = String::from_utf16_lossy(&entry.szModule[..name_len]);
                if name.eq_ignore_ascii_case("YuanShen.exe") {
                    found_base = Some(entry.modBaseAddr as usize as u64);
                    break;
                }
                #[expect(unsafe_code, reason = "Advances to the next MODULEENTRY32W record")]
                if unsafe { Module32NextW(snapshot, &raw mut entry) }.is_err() {
                    break;
                }
            }
        }
        #[expect(unsafe_code, reason = "Closes the ToolHelp snapshot handle")]
        let _ = unsafe { CloseHandle(snapshot) };

        let Some(module_base) = found_base else {
            #[expect(
                unsafe_code,
                reason = "Closes the process handle when YuanShen.exe module is missing"
            )]
            let _ = unsafe { CloseHandle(handle) };
            return Err(format!("进程 {pid} 中未找到 YuanShen.exe 主模块"));
        };

        Ok(Self {
            handle,
            module_base,
        })
    }

    /// Returns the loaded `YuanShen.exe` base address in the target process.
    pub(crate) const fn module_base(&self) -> u64 {
        self.module_base
    }

    /// Enumerates committed, readable, non-guard virtual memory regions.
    ///
    /// The scanner uses this to search the game's decrypted IL2CPP metadata
    /// strings for equipment-related method and field names without writing.
    pub(crate) fn readable_regions(&self) -> Vec<(u64, usize)> {
        use windows::Win32::System::Memory::{
            MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQueryEx,
        };

        let mut regions = Vec::new();
        let mut address = 0_u64;
        loop {
            let mut info = MEMORY_BASIC_INFORMATION::default();
            #[expect(
                unsafe_code,
                reason = "Queries one read-only virtual memory region descriptor"
            )]
            let written = unsafe {
                VirtualQueryEx(
                    self.handle,
                    Some(usize::try_from(address).unwrap_or(0) as *const c_void),
                    &raw mut info,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if written == 0 {
                break;
            }
            let base = info.BaseAddress as usize as u64;
            let size = info.RegionSize;
            let no_access = (info.Protect & PAGE_NOACCESS).0 != 0;
            let guard = (info.Protect & PAGE_GUARD).0 != 0;
            if info.State == MEM_COMMIT && !no_access && !guard && size > 0 {
                regions.push((base, size));
            }
            let next = base.saturating_add(size as u64);
            if next <= address || next > 0x7FFF_FFFF_FFFF {
                break;
            }
            address = next;
        }
        regions
    }
}

#[cfg(all(test, target_os = "windows"))]
impl Drop for ExternalProcessMemory {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;

        #[expect(unsafe_code, reason = "Closes the read-only process handle on drop")]
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

#[cfg(all(test, target_os = "windows"))]
impl MemoryReader for ExternalProcessMemory {
    fn read_bytes(&self, address: u64, out: &mut [u8]) -> Option<()> {
        use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;

        if out.is_empty() {
            return Some(());
        }
        if !is_plausible_pointer(address) {
            return None;
        }
        let mut read = 0_usize;
        #[expect(
            unsafe_code,
            reason = "Performs a strictly read-only ReadProcessMemory call on the opened handle"
        )]
        let ok = unsafe {
            ReadProcessMemory(
                self.handle,
                usize::try_from(address).ok()? as *const c_void,
                out.as_mut_ptr().cast::<c_void>(),
                out.len(),
                Some(&raw mut read),
            )
        };
        if ok.is_ok() && read == out.len() {
            Some(())
        } else {
            None
        }
    }
}
