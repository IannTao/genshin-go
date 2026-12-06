//! In-process IL2CPP runtime API discovery for the wear bridge.
//!
//! The CN 7.2.0 client statically links IL2CPP into `YuanShen.exe`; its PE
//! export table does not list the `il2cpp_*` entry points. Some protected
//! builds still resolve them through `GetProcAddress`, so this module probes
//! the loaded main module (and `GameAssembly.dll` for future builds) and
//! exposes the runtime helpers needed to enumerate managed classes and
//! methods. Nothing here writes game memory.

#![cfg(target_os = "windows")]

use std::{
    ffi::{CStr, CString, c_char, c_void},
    fmt::Write as _,
};

use windows::{
    Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
    core::PCSTR,
};

use super::{
    memory::{CurrentProcessMemory, MemoryReader},
    schema,
};

/// IL2CPP runtime entry points the wear bridge can use.
const CANDIDATE_EXPORTS: &[&str] = &[
    "il2cpp_domain_get",
    "il2cpp_domain_get_assemblies",
    "il2cpp_domain_assembly_open",
    "il2cpp_assembly_get_image",
    "il2cpp_image_get_name",
    "il2cpp_image_get_class_count",
    "il2cpp_image_get_class",
    "il2cpp_class_from_name",
    "il2cpp_class_get_name",
    "il2cpp_class_get_namespace",
    "il2cpp_class_get_type",
    "il2cpp_class_get_methods",
    "il2cpp_class_get_method_from_name",
    "il2cpp_class_get_fields",
    "il2cpp_class_get_field_from_name",
    "il2cpp_field_get_name",
    "il2cpp_field_get_type",
    "il2cpp_field_get_offset",
    "il2cpp_method_get_name",
    "il2cpp_method_get_param_count",
    "il2cpp_method_get_param",
    "il2cpp_method_get_return_type",
    "il2cpp_method_get_class",
    "il2cpp_method_get_flags",
    "il2cpp_type_get_name",
    "il2cpp_type_get_object",
    "il2cpp_object_get_class",
    "il2cpp_array_length",
    "il2cpp_string_new",
    "il2cpp_object_new",
    "il2cpp_gchandle_new",
    "il2cpp_gchandle_free",
    "il2cpp_thread_attach",
    "il2cpp_thread_detach",
    "il2cpp_runtime_invoke",
    "il2cpp_resolve_icall",
];

/// Assemblies that expose `UnityEngine.Object`.
const UNITY_ASSEMBLIES: &[&str] = &[
    "UnityEngine.CoreModule",
    "UnityEngine.CoreModule.dll",
    "UnityEngine",
    "UnityEngine.dll",
];

/// Names the wear bridge needs before it can enumerate and invoke methods.
const REQUIRED_EXPORTS: &[&str] = &[
    "il2cpp_domain_get",
    "il2cpp_domain_assembly_open",
    "il2cpp_assembly_get_image",
    "il2cpp_class_from_name",
    "il2cpp_class_get_methods",
    "il2cpp_method_get_name",
    "il2cpp_method_get_param_count",
    "il2cpp_method_get_param",
    "il2cpp_method_get_return_type",
    "il2cpp_type_get_name",
];

/// Resolved in-process IL2CPP API entry points.
pub(crate) struct Il2CppApi {
    exports: Vec<(&'static str, usize)>,
    missing: Vec<&'static str>,
}

impl Il2CppApi {
    /// Probes the loaded main module and `GameAssembly.dll` for IL2CPP exports.
    pub(crate) fn load() -> Self {
        let modules = [None, Some("GameAssembly.dll")];
        let mut exports = Vec::with_capacity(CANDIDATE_EXPORTS.len());
        let mut missing = Vec::new();
        for name in CANDIDATE_EXPORTS {
            let address = modules
                .iter()
                .find_map(|module| resolve_export(module.as_deref(), name));
            match address {
                Some(address) => exports.push((*name, address)),
                None => missing.push(*name),
            }
        }
        Self { exports, missing }
    }

    /// Returns whether every entry point needed for enumeration resolved.
    pub(crate) fn is_complete(&self) -> bool {
        REQUIRED_EXPORTS
            .iter()
            .all(|name| self.address(name).is_some())
    }

    /// Returns whether one optional entry point resolved.
    pub(crate) fn supports(&self, name: &str) -> bool {
        self.address(name).is_some()
    }

    /// Returns the address of one resolved entry point.
    pub(crate) fn address(&self, name: &str) -> Option<usize> {
        self.exports
            .iter()
            .find_map(|(entry, address)| (*entry == name).then_some(*address))
    }

    /// Returns one resolved entry point, typed by the caller.
    fn function<T: Copy>(&self, name: &str) -> Option<T> {
        let address = self.address(name)?;
        // SAFETY: the address comes from `GetProcAddress` for an exported
        // function and every caller supplies the signature documented by
        // IL2CPP for that name.
        #[expect(
            unsafe_code,
            reason = "Reinterprets a resolved exported function address as its documented C signature"
        )]
        Some(unsafe { std::mem::transmute_copy(&address) })
    }

    /// Lists every method of one class with decoded parameter and return names.
    #[expect(
        clippy::too_many_lines,
        reason = "Walks method metadata and decodes name, parameters, return type, flags and entry"
    )]
    pub(crate) fn describe_class(
        &self,
        image: *mut c_void,
        namespace: &str,
        class_name: &str,
    ) -> Result<Vec<MethodSignature>, String> {
        let class_from_name: unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *const c_char,
        ) -> *mut c_void = self
            .function("il2cpp_class_from_name")
            .ok_or_else(|| "缺少 il2cpp_class_from_name".to_owned())?;
        let class_get_methods: unsafe extern "C" fn(
            *mut c_void,
            *mut *mut c_void,
        ) -> *const c_void = self
            .function("il2cpp_class_get_methods")
            .ok_or_else(|| "缺少 il2cpp_class_get_methods".to_owned())?;
        let method_get_name: unsafe extern "C" fn(*const c_void) -> *const c_char = self
            .function("il2cpp_method_get_name")
            .ok_or_else(|| "缺少 il2cpp_method_get_name".to_owned())?;
        let method_get_param_count: unsafe extern "C" fn(*const c_void) -> u32 = self
            .function("il2cpp_method_get_param_count")
            .ok_or_else(|| "缺少 il2cpp_method_get_param_count".to_owned())?;
        let method_get_param: unsafe extern "C" fn(*const c_void, u32) -> *const c_void = self
            .function("il2cpp_method_get_param")
            .ok_or_else(|| "缺少 il2cpp_method_get_param".to_owned())?;
        let method_get_return_type: unsafe extern "C" fn(*const c_void) -> *const c_void = self
            .function("il2cpp_method_get_return_type")
            .ok_or_else(|| "缺少 il2cpp_method_get_return_type".to_owned())?;
        let method_get_flags: Option<unsafe extern "C" fn(*const c_void, *mut u32) -> u32> =
            self.function("il2cpp_method_get_flags");
        let type_get_name: unsafe extern "C" fn(*const c_void) -> *const c_char = self
            .function("il2cpp_type_get_name")
            .ok_or_else(|| "缺少 il2cpp_type_get_name".to_owned())?;

        let namespace =
            CString::new(namespace).map_err(|error| format!("命名空间包含 NUL：{error}"))?;
        let class_name =
            CString::new(class_name).map_err(|error| format!("类名包含 NUL：{error}"))?;

        // SAFETY: all pointers come from the in-process IL2CPP runtime and the
        // caller supplied a valid image handle.
        #[expect(unsafe_code, reason = "Calls the in-process IL2CPP class metadata API")]
        let raw_class = unsafe { class_from_name(image, namespace.as_ptr(), class_name.as_ptr()) };
        if raw_class.is_null() {
            return Err("IL2CPP 中找不到该类".to_owned());
        }

        let mem = CurrentProcessMemory::open();
        let mut out = Vec::new();
        let mut iterator = std::ptr::null_mut();
        loop {
            // SAFETY: `iterator` is owned by this loop and `raw_class` stays
            // valid for the lifetime of the loaded image.
            #[expect(unsafe_code, reason = "Calls the in-process IL2CPP method iterator")]
            let method = unsafe { class_get_methods(raw_class, &raw mut iterator) };
            if method.is_null() {
                break;
            }
            // SAFETY: `method` is a non-null MethodInfo pointer returned by
            // IL2CPP; each accessor only reads immutable metadata.
            #[expect(unsafe_code, reason = "Reads method metadata through the IL2CPP API")]
            let name = unsafe { c_string(method_get_name(method)) };
            // SAFETY: see above.
            #[expect(unsafe_code, reason = "Reads method metadata through the IL2CPP API")]
            let param_count = unsafe { method_get_param_count(method) };
            let mut params = Vec::with_capacity(param_count as usize);
            for index in 0..param_count {
                // SAFETY: `index` is below the count reported by IL2CPP.
                #[expect(
                    unsafe_code,
                    reason = "Reads method parameter metadata through the IL2CPP API"
                )]
                let param = unsafe { method_get_param(method, index) };
                // SAFETY: `param` is a TypeInfo pointer owned by IL2CPP.
                #[expect(
                    unsafe_code,
                    reason = "Reads a parameter type name through the IL2CPP API"
                )]
                let param_name = unsafe {
                    if param.is_null() {
                        "?".to_owned()
                    } else {
                        c_string(type_get_name(param))
                    }
                };
                params.push(param_name);
            }
            // SAFETY: see above.
            #[expect(unsafe_code, reason = "Reads the return type through the IL2CPP API")]
            let return_type = unsafe { method_get_return_type(method) };
            // SAFETY: `return_type` is a TypeInfo pointer owned by IL2CPP.
            #[expect(
                unsafe_code,
                reason = "Reads the return type name through the IL2CPP API"
            )]
            let return_name = unsafe {
                if return_type.is_null() {
                    "?".to_owned()
                } else {
                    c_string(type_get_name(return_type))
                }
            };
            let mut iflags = 0_u32;
            let flags = match method_get_flags {
                // SAFETY: `method` is a valid MethodInfo pointer; `iflags` is writable.
                #[expect(unsafe_code, reason = "Reads method flags through the IL2CPP API")]
                Some(get_flags) => unsafe { get_flags(method, &raw mut iflags) },
                None => 0,
            };
            let entry = mem
                .as_ref()
                .and_then(|mem| {
                    mem.read_u64(
                        (method as usize as u64).saturating_add(schema::METHOD_POINTER_OFF),
                    )
                })
                .map_or(0, |value| usize::try_from(value).unwrap_or(0));
            out.push(MethodSignature {
                name,
                params,
                return_name,
                is_static: (flags & 0x0010) != 0,
                entry,
            });
        }
        Ok(out)
    }

    /// Resolves one class by namespace and name.
    pub(crate) fn find_class(
        &self,
        image: *mut c_void,
        namespace: &str,
        class_name: &str,
    ) -> Result<*mut c_void, String> {
        let class_from_name: unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *const c_char,
        ) -> *mut c_void = self
            .function("il2cpp_class_from_name")
            .ok_or_else(|| "缺少 il2cpp_class_from_name".to_owned())?;
        let namespace =
            CString::new(namespace).map_err(|error| format!("命名空间包含 NUL：{error}"))?;
        let class_name =
            CString::new(class_name).map_err(|error| format!("类名包含 NUL：{error}"))?;
        // SAFETY: `image` comes from `open_image`; both strings outlive the call.
        #[expect(
            unsafe_code,
            reason = "Resolves one managed class through the IL2CPP API"
        )]
        let class = unsafe { class_from_name(image, namespace.as_ptr(), class_name.as_ptr()) };
        if class.is_null() {
            return Err(format!("IL2CPP 中找不到类 {namespace:?}.{class_name:?}"));
        }
        Ok(class)
    }

    /// Resolves one method of a class by name and parameter count.
    pub(crate) fn find_method(
        &self,
        class: *mut c_void,
        method_name: &str,
        param_count: usize,
    ) -> Result<*const c_void, String> {
        let class_get_method_from_name: unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            i32,
        ) -> *const c_void = self
            .function("il2cpp_class_get_method_from_name")
            .ok_or_else(|| "缺少 il2cpp_class_get_method_from_name".to_owned())?;
        let method_name =
            CString::new(method_name).map_err(|error| format!("方法名包含 NUL：{error}"))?;
        let param_count =
            i32::try_from(param_count).map_err(|_| "方法参数数量超出范围".to_owned())?;
        // SAFETY: `class` comes from `find_class`; `method_name` outlives the call.
        #[expect(
            unsafe_code,
            reason = "Resolves one managed method through the IL2CPP API"
        )]
        let method =
            unsafe { class_get_method_from_name(class, method_name.as_ptr(), param_count) };
        if method.is_null() {
            return Err(format!(
                "IL2CPP 中找不到方法 {}（参数 {} 个）",
                method_name.to_string_lossy(),
                param_count
            ));
        }
        Ok(method)
    }

    /// Resolves the managed image that contains the gameplay classes.
    pub(crate) fn open_image(&self, assembly_names: &[&str]) -> Result<*mut c_void, String> {
        let domain_get: unsafe extern "C" fn() -> *mut c_void = self
            .function("il2cpp_domain_get")
            .ok_or_else(|| "缺少 il2cpp_domain_get".to_owned())?;
        let assembly_open: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void = self
            .function("il2cpp_domain_assembly_open")
            .ok_or_else(|| "缺少 il2cpp_domain_assembly_open".to_owned())?;
        let assembly_get_image: unsafe extern "C" fn(*mut c_void) -> *mut c_void = self
            .function("il2cpp_assembly_get_image")
            .ok_or_else(|| "缺少 il2cpp_assembly_get_image".to_owned())?;

        // SAFETY: calls the in-process IL2CPP domain API with no borrowed data.
        #[expect(unsafe_code, reason = "Calls the in-process IL2CPP domain API")]
        let domain = unsafe { domain_get() };
        if domain.is_null() {
            return Err("il2cpp_domain_get 返回空".to_owned());
        }
        for assembly in assembly_names {
            let Ok(name) = CString::new(*assembly) else {
                continue;
            };
            // SAFETY: `domain` comes from `domain_get`; `name` outlives the call.
            #[expect(
                unsafe_code,
                reason = "Opens a managed assembly by name through the IL2CPP API"
            )]
            let raw_assembly = unsafe { assembly_open(domain, name.as_ptr()) };
            if raw_assembly.is_null() {
                continue;
            }
            // SAFETY: `raw_assembly` is a non-null Assembly pointer.
            #[expect(unsafe_code, reason = "Reads the image handle of a managed assembly")]
            let image = unsafe { assembly_get_image(raw_assembly) };
            if !image.is_null() {
                return Ok(image);
            }
        }
        Err(format!("无法打开托管程序集：{assembly_names:?}"))
    }

    /// Returns every assembly loaded in the IL2CPP domain.
    pub(crate) fn assemblies(&self) -> Result<Vec<*mut c_void>, String> {
        let domain_get: unsafe extern "C" fn() -> *mut c_void = self
            .function("il2cpp_domain_get")
            .ok_or_else(|| "缺少 il2cpp_domain_get".to_owned())?;
        let get_assemblies: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const *mut c_void =
            self.function("il2cpp_domain_get_assemblies")
                .ok_or_else(|| "缺少 il2cpp_domain_get_assemblies".to_owned())?;
        // SAFETY: both calls operate on the current process' IL2CPP domain.
        #[expect(unsafe_code, reason = "Enumerates the in-process IL2CPP assemblies")]
        let domain = unsafe { domain_get() };
        if domain.is_null() {
            return Err("il2cpp_domain_get 返回空".to_owned());
        }
        let mut count = 0_usize;
        // SAFETY: `domain` is valid and `count` is writable.
        #[expect(unsafe_code, reason = "Enumerates the in-process IL2CPP assemblies")]
        let array = unsafe { get_assemblies(domain, &raw mut count) };
        if array.is_null() || count == 0 {
            return Ok(Vec::new());
        }
        let cap = count.min(512);
        let mut out = Vec::with_capacity(cap);
        for index in 0..cap {
            // SAFETY: `index` is below the count reported by IL2CPP.
            #[expect(unsafe_code, reason = "Reads one IL2CPP assembly pointer")]
            let assembly = unsafe { *array.add(index) };
            if !assembly.is_null() {
                out.push(assembly);
            }
        }
        Ok(out)
    }

    /// Returns the image of one loaded assembly.
    pub(crate) fn assembly_image(&self, assembly: *mut c_void) -> Result<*mut c_void, String> {
        let assembly_get_image: unsafe extern "C" fn(*mut c_void) -> *mut c_void = self
            .function("il2cpp_assembly_get_image")
            .ok_or_else(|| "缺少 il2cpp_assembly_get_image".to_owned())?;
        // SAFETY: `assembly` comes from `assemblies`.
        #[expect(unsafe_code, reason = "Reads the image of one IL2CPP assembly")]
        let image = unsafe { assembly_get_image(assembly) };
        if image.is_null() {
            return Err("il2cpp_assembly_get_image 返回空".to_owned());
        }
        Ok(image)
    }

    /// Reads one image name from the IL2CPP domain.
    pub(crate) fn image_name(&self, image: *mut c_void) -> Result<String, String> {
        let get_name: unsafe extern "C" fn(*mut c_void) -> *const c_char = self
            .function("il2cpp_image_get_name")
            .ok_or_else(|| "缺少 il2cpp_image_get_name".to_owned())?;
        // SAFETY: `image` comes from `open_image` or `assemblies`.
        #[expect(unsafe_code, reason = "Reads one IL2CPP image name")]
        let pointer = unsafe { get_name(image) };
        // SAFETY: IL2CPP owns the returned NUL-terminated string.
        #[expect(unsafe_code, reason = "Reads one IL2CPP image name")]
        let name = unsafe { c_string(pointer) };
        Ok(name)
    }

    /// Returns every class defined in one IL2CPP image.
    pub(crate) fn image_classes(&self, image: *mut c_void) -> Result<Vec<*mut c_void>, String> {
        let get_count: unsafe extern "C" fn(*mut c_void) -> usize = self
            .function("il2cpp_image_get_class_count")
            .ok_or_else(|| "缺少 il2cpp_image_get_class_count".to_owned())?;
        let get_class: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void = self
            .function("il2cpp_image_get_class")
            .ok_or_else(|| "缺少 il2cpp_image_get_class".to_owned())?;
        // SAFETY: `image` comes from `open_image` or `assemblies`.
        #[expect(unsafe_code, reason = "Enumerates the classes of one IL2CPP image")]
        let count = unsafe { get_count(image) };
        let cap = count.min(200_000);
        let mut out = Vec::with_capacity(cap);
        for index in 0..cap {
            // SAFETY: `index` is below the count reported by IL2CPP.
            #[expect(unsafe_code, reason = "Reads one IL2CPP class pointer")]
            let class = unsafe { get_class(image, index) };
            if !class.is_null() {
                out.push(class);
            }
        }
        Ok(out)
    }

    /// Returns the managed `System.Type` object for one class.
    pub(crate) fn class_type_object(&self, class: *mut c_void) -> Result<*mut c_void, String> {
        let get_type: unsafe extern "C" fn(*mut c_void) -> *const c_void = self
            .function("il2cpp_class_get_type")
            .ok_or_else(|| "缺少 il2cpp_class_get_type".to_owned())?;
        let type_get_object: unsafe extern "C" fn(*const c_void) -> *mut c_void = self
            .function("il2cpp_type_get_object")
            .ok_or_else(|| "缺少 il2cpp_type_get_object".to_owned())?;
        // SAFETY: `class` comes from `find_class` or `image_classes`.
        #[expect(unsafe_code, reason = "Resolves the System.Type of one IL2CPP class")]
        let type_pointer = unsafe { get_type(class) };
        if type_pointer.is_null() {
            return Err("il2cpp_class_get_type 返回空".to_owned());
        }
        // SAFETY: `type_pointer` is a valid Il2CppType pointer.
        #[expect(unsafe_code, reason = "Resolves the System.Type of one IL2CPP class")]
        let object = unsafe { type_get_object(type_pointer) };
        if object.is_null() {
            return Err("il2cpp_type_get_object 返回空".to_owned());
        }
        Ok(object)
    }

    /// Calls the standard Unity `FindObjectsOfType(Type)` query.
    ///
    /// The caller must have attached the current thread to the IL2CPP domain.
    /// The returned pointers are live managed objects; this function only reads
    /// the managed array and never mutates game state.
    pub(crate) fn find_objects_of_type(
        &self,
        type_object: *mut c_void,
    ) -> Result<Vec<*mut c_void>, String> {
        let image = self.open_image(UNITY_ASSEMBLIES)?;
        let object_class = self.find_class(image, "UnityEngine", "Object")?;
        let method = self
            .find_method(object_class, "FindObjectsOfType", 1)
            .or_else(|_| {
                let resources = self.find_class(image, "UnityEngine", "Resources")?;
                self.find_method(resources, "FindObjectsOfTypeAll", 1)
            })?;
        let mut params = [type_object];
        let array = self.invoke(method, std::ptr::null_mut(), &mut params)?;
        if array.is_null() {
            return Ok(Vec::new());
        }
        let array_length: unsafe extern "C" fn(*mut c_void) -> u32 = self
            .function("il2cpp_array_length")
            .ok_or_else(|| "缺少 il2cpp_array_length".to_owned())?;
        // SAFETY: `array` is the managed array returned by the Unity query.
        #[expect(unsafe_code, reason = "Reads the length of the managed object array")]
        let length = unsafe { array_length(array) } as usize;
        let mem =
            CurrentProcessMemory::open().ok_or_else(|| "无法定位当前游戏主模块基址".to_owned())?;
        let mut out = Vec::with_capacity(length.min(1024));
        for index in 0..length.min(1024) {
            let address = (array as usize)
                .checked_add(0x20)
                .and_then(|base| base.checked_add(index.checked_mul(8)?))
                .and_then(|value| u64::try_from(value).ok());
            let Some(object) = address.and_then(|address| mem.read_u64(address)) else {
                continue;
            };
            if object != 0 {
                out.push(object as *mut c_void);
            }
        }
        Ok(out)
    }

    /// Lists every field of one class with its runtime offset.
    pub(crate) fn describe_fields(
        &self,
        class: *mut c_void,
    ) -> Result<Vec<FieldSignature>, String> {
        let class_get_fields: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> *const c_void =
            self.function("il2cpp_class_get_fields")
                .ok_or_else(|| "缺少 il2cpp_class_get_fields".to_owned())?;
        let field_get_name: unsafe extern "C" fn(*const c_void) -> *const c_char = self
            .function("il2cpp_field_get_name")
            .ok_or_else(|| "缺少 il2cpp_field_get_name".to_owned())?;
        let field_get_type: unsafe extern "C" fn(*const c_void) -> *const c_void = self
            .function("il2cpp_field_get_type")
            .ok_or_else(|| "缺少 il2cpp_field_get_type".to_owned())?;
        let field_get_offset: unsafe extern "C" fn(*const c_void) -> usize = self
            .function("il2cpp_field_get_offset")
            .ok_or_else(|| "缺少 il2cpp_field_get_offset".to_owned())?;
        let type_get_name: unsafe extern "C" fn(*const c_void) -> *const c_char = self
            .function("il2cpp_type_get_name")
            .ok_or_else(|| "缺少 il2cpp_type_get_name".to_owned())?;

        let mut out = Vec::new();
        let mut iterator = std::ptr::null_mut();
        loop {
            // SAFETY: `iterator` is owned by this loop and `class` is a live class.
            #[expect(unsafe_code, reason = "Calls the in-process IL2CPP field iterator")]
            let field = unsafe { class_get_fields(class, &raw mut iterator) };
            if field.is_null() {
                break;
            }
            // SAFETY: `field` is a non-null FieldInfo pointer returned by IL2CPP.
            #[expect(unsafe_code, reason = "Reads field metadata through the IL2CPP API")]
            let name = unsafe { c_string(field_get_name(field)) };
            // SAFETY: see above.
            #[expect(unsafe_code, reason = "Reads field metadata through the IL2CPP API")]
            let type_pointer = unsafe { field_get_type(field) };
            // SAFETY: `type_pointer` is a TypeInfo pointer owned by IL2CPP.
            #[expect(unsafe_code, reason = "Reads a field type name through the IL2CPP API")]
            let type_name = unsafe {
                if type_pointer.is_null() {
                    "?".to_owned()
                } else {
                    c_string(type_get_name(type_pointer))
                }
            };
            // SAFETY: `field` is a valid FieldInfo pointer.
            #[expect(
                unsafe_code,
                reason = "Reads a field runtime offset through the IL2CPP API"
            )]
            let offset = unsafe { field_get_offset(field) };
            out.push(FieldSignature {
                name,
                type_name,
                offset,
            });
        }
        Ok(out)
    }

    /// Reads the runtime class name of one managed object.
    pub(crate) fn object_class_name(&self, object: *mut c_void) -> Result<String, String> {
        let object_get_class: unsafe extern "C" fn(*mut c_void) -> *mut c_void = self
            .function("il2cpp_object_get_class")
            .ok_or_else(|| "缺少 il2cpp_object_get_class".to_owned())?;
        let class_get_name: unsafe extern "C" fn(*mut c_void) -> *const c_char = self
            .function("il2cpp_class_get_name")
            .ok_or_else(|| "缺少 il2cpp_class_get_name".to_owned())?;
        // SAFETY: `object` is a live managed object returned by the Unity query.
        #[expect(unsafe_code, reason = "Reads the runtime class of a managed object")]
        let class = unsafe { object_get_class(object) };
        if class.is_null() {
            return Err("il2cpp_object_get_class 返回空".to_owned());
        }
        // SAFETY: `class` is a valid Il2CppClass pointer.
        #[expect(
            unsafe_code,
            reason = "Reads the runtime class name of a managed object"
        )]
        let name = unsafe { c_string(class_get_name(class)) };
        Ok(name)
    }

    /// Attaches the caller thread to the IL2CPP domain before a managed call.
    pub(crate) fn attach_thread(&self) -> Result<*mut c_void, String> {
        let domain_get: unsafe extern "C" fn() -> *mut c_void = self
            .function("il2cpp_domain_get")
            .ok_or_else(|| "缺少 il2cpp_domain_get".to_owned())?;
        let thread_attach: unsafe extern "C" fn(*mut c_void) -> *mut c_void = self
            .function("il2cpp_thread_attach")
            .ok_or_else(|| "缺少 il2cpp_thread_attach".to_owned())?;
        // SAFETY: both calls operate on the current process' IL2CPP domain.
        #[expect(
            unsafe_code,
            reason = "Attaches the agent worker thread to the IL2CPP domain"
        )]
        let domain = unsafe { domain_get() };
        if domain.is_null() {
            return Err("il2cpp_domain_get 返回空".to_owned());
        }
        // SAFETY: `domain` is a non-null domain pointer.
        #[expect(
            unsafe_code,
            reason = "Attaches the agent worker thread to the IL2CPP domain"
        )]
        let thread = unsafe { thread_attach(domain) };
        if thread.is_null() {
            return Err("il2cpp_thread_attach 返回空".to_owned());
        }
        Ok(thread)
    }

    /// Detaches a thread previously attached with [`Self::attach_thread`].
    pub(crate) fn detach_thread(&self, thread: *mut c_void) {
        let Some(detach): Option<unsafe extern "C" fn(*mut c_void)> =
            self.function("il2cpp_thread_detach")
        else {
            return;
        };
        // SAFETY: `thread` was returned by `attach_thread` and is not used again.
        #[expect(
            unsafe_code,
            reason = "Detaches the agent worker thread from the IL2CPP domain"
        )]
        unsafe {
            detach(thread);
        }
    }

    /// Invokes one managed method and reports a managed exception as an error.
    pub(crate) fn invoke(
        &self,
        method: *const c_void,
        object: *mut c_void,
        params: &mut [*mut c_void],
    ) -> Result<*mut c_void, String> {
        let runtime_invoke: unsafe extern "C" fn(
            *const c_void,
            *mut c_void,
            *mut *mut c_void,
            *mut *mut c_void,
        ) -> *mut c_void = self
            .function("il2cpp_runtime_invoke")
            .ok_or_else(|| "缺少 il2cpp_runtime_invoke".to_owned())?;
        let mut exception = std::ptr::null_mut();
        // SAFETY: `method` and `object` were resolved from the same live IL2CPP
        // domain, and `params` points at one slot per declared parameter.
        #[expect(
            unsafe_code,
            reason = "Invokes one managed method selected by the verified wear entry"
        )]
        let result =
            unsafe { runtime_invoke(method, object, params.as_mut_ptr(), &raw mut exception) };
        if !exception.is_null() {
            return Err(format!(
                "托管方法抛出异常（Il2CppException=0x{:X}）",
                exception as usize
            ));
        }
        Ok(result)
    }

    /// Returns a diagnostic report of the resolved and missing exports.
    pub(crate) fn report(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "resolved={} missing={} complete={}",
            self.exports.len(),
            self.missing.len(),
            self.is_complete()
        );
        for (name, address) in &self.exports {
            let _ = writeln!(out, "  {name}=0x{address:X}");
        }
        for name in &self.missing {
            let _ = writeln!(out, "  {name}=缺失");
        }
        out
    }
}

/// One managed method signature reported by the probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MethodSignature {
    /// Managed method name.
    pub(crate) name: String,
    /// Managed parameter type names in declaration order.
    pub(crate) params: Vec<String>,
    /// Managed return type name.
    pub(crate) return_name: String,
    /// Whether the method is static.
    pub(crate) is_static: bool,
    /// Runtime method entry pointer, when it could be read.
    pub(crate) entry: usize,
}

impl MethodSignature {
    /// Returns whether the method takes exactly the two artifact GUIDs.
    pub(crate) fn takes_two_u64(&self) -> bool {
        self.params.len() == 2
            && self
                .params
                .iter()
                .all(|param| param == "System.UInt64" || param == "System.Int64")
    }

    /// Formats one signature for the probe report.
    pub(crate) fn display(&self) -> String {
        format!(
            "{}({}) -> {}",
            if self.is_static { "static " } else { "" },
            self.params.join(", "),
            self.return_name
        )
    }
}

/// One managed field signature reported by the probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldSignature {
    /// Managed field name.
    pub(crate) name: String,
    /// Managed field type name.
    pub(crate) type_name: String,
    /// Runtime instance field offset.
    pub(crate) offset: usize,
}

impl FieldSignature {
    /// Formats one field for the probe report.
    pub(crate) fn display(&self) -> String {
        format!("+0x{:X} {} {}", self.offset, self.type_name, self.name)
    }
}

/// Reads a NUL-terminated UTF-8 string returned by IL2CPP.
///
/// # Safety
///
/// `pointer` must be null or point at a valid NUL-terminated string owned by
/// the in-process IL2CPP runtime.
#[expect(
    unsafe_code,
    reason = "Reads a C string owned by the in-process IL2CPP runtime"
)]
unsafe fn c_string(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return "?".to_owned();
    }
    // SAFETY: guaranteed by the caller contract.
    unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned()
}

/// Resolves one export from the main module or one named module.
fn resolve_export(module_name: Option<&str>, name: &str) -> Option<usize> {
    let wide: Option<Vec<u16>> = module_name.map(|module_name| {
        let mut wide: Vec<u16> = module_name.encode_utf16().collect();
        wide.push(0);
        wide
    });
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string.
    #[expect(
        unsafe_code,
        reason = "Resolves the loaded game or GameAssembly module handle"
    )]
    let module = unsafe {
        match wide {
            Some(wide) => GetModuleHandleW(windows::core::PCWSTR(wide.as_ptr())),
            None => GetModuleHandleW(windows::core::PCWSTR::null()),
        }
    }
    .ok()?;
    if module.0.is_null() {
        return None;
    }
    let name = CString::new(name).ok()?;
    // SAFETY: `module` is a live loaded module and `name` is NUL-terminated.
    #[expect(
        unsafe_code,
        reason = "Looks up one IL2CPP export through the Windows loader"
    )]
    let procedure = unsafe { GetProcAddress(module, PCSTR(name.as_ptr().cast())) }?;
    Some(procedure as usize)
}

#[cfg(test)]
mod tests {
    use super::MethodSignature;

    #[test]
    fn two_u64_signature_recognizes_guid_pair() {
        let signature = MethodSignature {
            name: "EquipRelic".to_owned(),
            params: vec!["System.UInt64".to_owned(), "System.UInt64".to_owned()],
            return_name: "System.Boolean".to_owned(),
            is_static: false,
            entry: 0,
        };
        assert!(signature.takes_two_u64());
        assert_eq!(
            signature.display(),
            "(System.UInt64, System.UInt64) -> System.Boolean"
        );
        let static_signature = MethodSignature {
            is_static: true,
            ..signature.clone()
        };
        assert_eq!(
            static_signature.display(),
            "static (System.UInt64, System.UInt64) -> System.Boolean"
        );
        let three = MethodSignature {
            name: "Other".to_owned(),
            params: vec![
                "System.UInt64".to_owned(),
                "System.UInt64".to_owned(),
                "System.UInt32".to_owned(),
            ],
            return_name: "System.Void".to_owned(),
            is_static: true,
            entry: 0,
        };
        assert!(!three.takes_two_u64());
    }
}
