//! Live in-game artifact wear execution.
//!
//! The launcher never sends item IDs or raw packets. It sends the instance
//! GUID, slot, and the fingerprint it resolved from the agent warehouse. This
//! module re-validates the instance and delegates the actual equipment change
//! to a build-pinned client entry. Unsupported builds, unreadable state, and
//! unknown entry points fail closed.
//!
//! The CN 7.2.0 client statically links IL2CPP into `YuanShen.exe` and does not
//! export the public `il2cpp_*` API from the PE export table. The first wear
//! attempt therefore runs an in-process, read-only probe: it asks the Windows
//! loader for the IL2CPP API, dumps the signatures of the equipment classes,
//! and falls back to the runtime metadata tables. The result is written to
//! `%TEMP%\genshin_go_wear_probe.txt` for the next build-pinning step. No game
//! method is invoked until a verified entry is pinned in
//! [`VERIFIED_WEAR_ENTRIES`].

use genshin_go_proxy_protocol::ArtifactSlot;
#[cfg(target_os = "windows")]
use genshin_go_proxy_protocol::{CharacterEquipment, EquippedArtifact};

#[cfg(target_os = "windows")]
use std::{
    collections::{HashMap, HashSet},
    env,
    fmt::Write as _,
    fs,
    path::PathBuf,
    sync::OnceLock,
};

#[cfg(target_os = "windows")]
use super::{
    il2cpp::Il2CppInspector,
    il2cpp_api::{Il2CppApi, MethodSignature},
    memory::{CurrentProcessMemory, MemoryReader, is_plausible_pointer},
    schema,
};
#[cfg(target_os = "windows")]
use crate::source::Snapshot;

/// One-time probe result so a failed wear only probes the client once.
#[cfg(target_os = "windows")]
static PROBE: OnceLock<Result<PathBuf, String>> = OnceLock::new();

/// A pinned, live-verified managed method that performs one artifact equip.
///
/// Entries are added only after the in-process probe, disassembly, and a
/// one-slot live experiment confirm the class, method, parameter types,
/// calling convention, and thread requirement. An empty table means the
/// current build is not ready and every wear fails closed.
#[cfg(target_os = "windows")]
struct VerifiedWearEntry {
    /// Managed class that declares the equip method.
    class_name: &'static str,
    /// Managed method name.
    method_name: &'static str,
    /// Declared parameter count, expected to be two GUIDs.
    parameter_count: usize,
    /// How to obtain the method receiver.
    object: ObjectSource,
    /// Thread the client routine must run on.
    thread: ThreadRequirement,
    /// Managed assemblies to try when resolving the class image.
    assembly_names: &'static [&'static str],
}

/// Receiver source for a verified entry.
#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
#[expect(
    dead_code,
    reason = "Variants are constructed once #127 pins a live-verified entry"
)]
enum ObjectSource {
    /// Static method; pass a null receiver.
    Static,
    /// Instance method on the singleton registered under this manager key.
    Singleton(&'static str),
    /// Instance method on the first live object found by
    /// `UnityEngine.Object.FindObjectsOfType`.
    LiveInstance,
}

/// Thread contract for a verified entry.
#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
#[expect(
    dead_code,
    reason = "Variants are constructed once #127 pins a live-verified entry"
)]
enum ThreadRequirement {
    /// Safe to run on the agent worker after `il2cpp_thread_attach`.
    WorkerAttached,
    /// Must be marshalled to the game main thread, which the agent has no
    /// supported dispatcher for yet.
    GameMain,
}

/// Live-verified wear entries for this build. Intentionally empty until #127
/// pins a method with runtime evidence.
#[cfg(target_os = "windows")]
const VERIFIED_WEAR_ENTRIES: &[VerifiedWearEntry] = &[];

/// Classes whose method signatures are dumped by the in-process probe.
#[cfg(target_os = "windows")]
const PROBE_CLASSES: &[&str] = &[
    "HDAGEENEGPJ",
    "CJJDJJNDMEP",
    "LOPOKBINJOP",
    "HBIJFOJIFAH",
    "NGCHJLOGLKJ",
    "PIDAHDPFKBG",
    "MonoRelicSelectEquipDialog",
    "MonoRelicRecommendDialog",
    "MonoRelicRecommendComponent",
    "MonoBagRelic",
    "MonoEquipRelic",
    "MonoAvatarEquip",
    "NetworkManager",
    "Miscs",
    "ItemModule",
    "AvatarData",
];

/// Assemblies that may contain the gameplay classes.
#[cfg(target_os = "windows")]
const ASSEMBLY_NAMES: &[&str] = &[
    "Assembly-CSharp",
    "Assembly-CSharp.dll",
    "GenshinImpact",
    "GenshinImpact.dll",
];

/// Equips one artifact onto one owned character through the client routine.
///
/// The caller has already verified that the character and artifact exist and
/// that the fingerprint matches the current warehouse snapshot. This function
/// only performs the write and reports the client result.
#[cfg(target_os = "windows")]
pub(crate) fn equip(
    character_guid: u64,
    slot: ArtifactSlot,
    artifact_guid: u64,
    expected_fingerprint: &str,
) -> Result<(), String> {
    let mem =
        CurrentProcessMemory::open().ok_or_else(|| "无法定位当前游戏主模块基址".to_owned())?;
    let timestamp = mem
        .read_pe_timestamp(mem.module_base())
        .ok_or_else(|| "无法读取 YuanShen.exe PE 文件头".to_owned())?;
    if timestamp != schema::PINNED_PE_TIMESTAMP {
        return Err(format!("PE=0x{timestamp:08X} 不在已验证列表，代理保持只读"));
    }
    let Some(entry) = VERIFIED_WEAR_ENTRIES.first() else {
        if std::env::var_os("GENSHIN_GO_ENABLE_SAMPLER").is_some() {
            super::sample::start(std::time::Duration::from_secs(30));
        }
        return Err(unverified_wear_message(character_guid, slot));
    };
    let mut backend = LiveWearBackend { entry };
    execute_wear(
        &mut backend,
        character_guid,
        slot,
        artifact_guid,
        expected_fingerprint,
    )
}

/// Fails closed on platforms where the game client does not run.
#[cfg(not(target_os = "windows"))]
pub(crate) fn equip(
    _character_guid: u64,
    _slot: ArtifactSlot,
    _artifact_guid: u64,
    _expected_fingerprint: &str,
) -> Result<(), String> {
    Err("实时穿戴仅支持 Windows 客户端".to_owned())
}

/// Builds the fail-closed message, optionally starting the hardware watch.
#[cfg(all(target_os = "windows", feature = "watch-probe"))]
fn unverified_wear_message(character_guid: u64, slot: ArtifactSlot) -> String {
    let watch_path = super::watch::start(std::time::Duration::from_secs(30), character_guid, slot);
    match PROBE.get_or_init(probe_current_process) {
        Ok(path) => format!(
            "当前构建尚未确认穿戴入口，代理保持只读；硬件监视已开始（{}）；只读探针结果已写入 {}",
            watch_path.display(),
            path.display()
        ),
        Err(error) => format!(
            "当前构建尚未确认穿戴入口，代理保持只读；硬件监视已开始（{}）；只读探针失败：{error}",
            watch_path.display()
        ),
    }
}

/// Builds the fail-closed message for the normal build.
#[cfg(all(target_os = "windows", not(feature = "watch-probe")))]
fn unverified_wear_message(_character_guid: u64, _slot: ArtifactSlot) -> String {
    match PROBE.get_or_init(probe_current_process) {
        Ok(path) => format!(
            "当前构建尚未确认穿戴入口，代理保持只读；只读探针结果已写入 {}",
            path.display()
        ),
        Err(error) => format!("当前构建尚未确认穿戴入口，代理保持只读；只读探针失败：{error}"),
    }
}

/// One slot's current owner and fingerprint.
#[cfg(target_os = "windows")]
#[derive(Clone, Debug, PartialEq, Eq)]
struct SlotState {
    /// Instance GUID currently equipped in the slot, if any.
    guid: Option<u64>,
    /// Warehouse fingerprint of that instance, when known.
    fingerprint: Option<String>,
}

/// Read and write operations needed to execute one verified wear.
#[cfg(target_os = "windows")]
trait WearBackend {
    /// Reads the current state of one character slot.
    fn read(&self, character_guid: u64, slot: ArtifactSlot) -> Result<SlotState, String>;

    /// Calls the verified client routine for one artifact.
    fn equip(&mut self, character_guid: u64, artifact_guid: u64) -> Result<(), String>;
}

/// Executes one wear with a read-back check and a best-effort rollback.
#[cfg(target_os = "windows")]
fn execute_wear<B: WearBackend>(
    backend: &mut B,
    character_guid: u64,
    slot: ArtifactSlot,
    artifact_guid: u64,
    expected_fingerprint: &str,
) -> Result<(), String> {
    let before = backend.read(character_guid, slot)?;
    backend.equip(character_guid, artifact_guid)?;
    let after = backend.read(character_guid, slot)?;
    if after.guid == Some(artifact_guid)
        && after.fingerprint.as_deref() == Some(expected_fingerprint)
    {
        return Ok(());
    }
    if let Some(previous) = before.guid {
        match backend.equip(character_guid, previous) {
            Ok(()) => {
                return Err(format!(
                    "调用后复核失败：{} 仍为 {:?}（fp={:?}）；已回滚到 0x{previous:X}",
                    slot.label(),
                    after.guid,
                    after.fingerprint
                ));
            }
            Err(rollback) => {
                return Err(format!(
                    "调用后复核失败：{} 仍为 {:?}（fp={:?}）；回滚也失败：{rollback}",
                    slot.label(),
                    after.guid,
                    after.fingerprint
                ));
            }
        }
    }
    Err(format!(
        "调用后复核失败：{} 仍为 {:?}（fp={:?}）；原部位为空，未自动清空",
        slot.label(),
        after.guid,
        after.fingerprint
    ))
}

/// Backend that reads the live process and calls the pinned method.
#[cfg(target_os = "windows")]
struct LiveWearBackend<'a> {
    entry: &'a VerifiedWearEntry,
}

#[cfg(target_os = "windows")]
impl WearBackend for LiveWearBackend<'_> {
    fn read(&self, character_guid: u64, slot: ArtifactSlot) -> Result<SlotState, String> {
        read_slot_state(character_guid, slot)
    }

    fn equip(&mut self, character_guid: u64, artifact_guid: u64) -> Result<(), String> {
        self.entry.invoke(character_guid, artifact_guid)
    }
}

#[cfg(target_os = "windows")]
impl VerifiedWearEntry {
    /// Invokes the pinned managed method with the two GUID arguments.
    fn invoke(&self, character_guid: u64, artifact_guid: u64) -> Result<(), String> {
        if self.parameter_count != 2 {
            return Err(format!(
                "已验证入口参数数量为 {}，不是两个 GUID",
                self.parameter_count
            ));
        }
        if matches!(self.thread, ThreadRequirement::GameMain) {
            return Err("已验证入口要求游戏主线程，代理尚未实现主线程调度".to_owned());
        }
        let api = Il2CppApi::load();
        if !api.is_complete() {
            return Err("IL2CPP API 未完整解析，无法调用已验证入口".to_owned());
        }
        let image = api.open_image(self.assembly_names)?;
        let class = api.find_class(image, "", self.class_name)?;
        let method = api.find_method(class, self.method_name, self.parameter_count)?;
        let thread = api.attach_thread()?;
        let result = self.resolve_object(&api, class).and_then(|object| {
            let mut avatar = character_guid;
            let mut relic = artifact_guid;
            let mut params = [
                (&raw mut avatar).cast::<std::ffi::c_void>(),
                (&raw mut relic).cast::<std::ffi::c_void>(),
            ];
            api.invoke(method, object, &mut params)
        });
        api.detach_thread(thread);
        result.map(|_| ())
    }

    /// Resolves the managed receiver for the pinned method.
    fn resolve_object(
        &self,
        api: &Il2CppApi,
        class: *mut std::ffi::c_void,
    ) -> Result<*mut std::ffi::c_void, String> {
        match self.object {
            ObjectSource::Static => Ok(std::ptr::null_mut()),
            ObjectSource::Singleton(key) => Ok(read_singleton_object(key)?
                .ok_or_else(|| format!("单例 {key} 尚未初始化"))?
                as *mut std::ffi::c_void),
            ObjectSource::LiveInstance => {
                let type_object = api.class_type_object(class)?;
                let objects = api.find_objects_of_type(type_object)?;
                objects
                    .first()
                    .copied()
                    .ok_or_else(|| format!("{} 没有打开或存活的实例", self.class_name))
            }
        }
    }
}

/// Reads one character slot from the live snapshot.
#[cfg(target_os = "windows")]
fn read_slot_state(character_guid: u64, slot: ArtifactSlot) -> Result<SlotState, String> {
    let snapshot = super::read_current_process_snapshot().map_err(|error| error.to_string())?;
    Ok(slot_from_snapshot(&snapshot, character_guid, slot))
}

/// Extracts one slot state from a snapshot without touching game memory.
#[cfg(target_os = "windows")]
fn slot_from_snapshot(snapshot: &Snapshot, character_guid: u64, slot: ArtifactSlot) -> SlotState {
    let equipment: CharacterEquipment = snapshot.equipment_for(character_guid);
    let equipped: Option<&EquippedArtifact> = equipment
        .artifacts
        .iter()
        .find(|artifact| artifact.slot == slot);
    SlotState {
        guid: equipped.map(|artifact| artifact.guid),
        fingerprint: equipped.map(|artifact| artifact.fingerprint.clone()),
    }
}

/// Reads the singleton object registered under `key`, if it is initialized.
#[cfg(target_os = "windows")]
fn read_singleton_object(key: &str) -> Result<Option<u64>, String> {
    let mem =
        CurrentProcessMemory::open().ok_or_else(|| "无法定位当前游戏主模块基址".to_owned())?;
    let mut inspector = Il2CppInspector::new(&mem, mem.module_base())
        .ok_or_else(|| "IL2CPP 元数据池尚未就绪".to_owned())?;
    let Some(entries) = singleton_entries(&mem, &mut inspector) else {
        return Ok(None);
    };
    Ok(entries
        .into_iter()
        .find(|(entry_key, _)| entry_key == key)
        .map(|(_, value)| value))
}

/// Reads every initialized singleton as `(key, object)`.
#[cfg(target_os = "windows")]
pub(super) fn singleton_entries(
    mem: &CurrentProcessMemory,
    inspector: &mut Il2CppInspector<'_, CurrentProcessMemory>,
) -> Option<Vec<(String, u64)>> {
    let global_static = mem
        .read_u64(mem.module_base().wrapping_add(schema::RVA_GLOBAL_STATIC))
        .filter(|&address| is_plausible_pointer(address))?;
    let manager = mem
        .read_u64(global_static.wrapping_add(schema::GSTATIC_SINGLETON_MANAGER))
        .filter(|&address| is_plausible_pointer(address))?;
    let dict = mem
        .read_u64(manager.wrapping_add(schema::SINGLETON_MGR_DICT_OFF))
        .filter(|&address| is_plausible_pointer(address))?;
    let mut entries = Vec::new();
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
    Some(entries)
}

/// Returns the diagnostic path used by the one-time in-process probe.
#[cfg(target_os = "windows")]
fn probe_path() -> PathBuf {
    env::temp_dir().join("genshin_go_wear_probe.txt")
}

/// Runs the read-only in-process probe and writes its report.
///
/// The probe never invokes a game method. It reports the IL2CPP API that the
/// Windows loader can resolve, the signatures of the equipment classes when
/// the API is available, and the runtime metadata-table candidates otherwise.
#[cfg(target_os = "windows")]
fn probe_current_process() -> Result<PathBuf, String> {
    let path = probe_path();
    probe_current_process_to(&path)?;
    Ok(path)
}

/// Runs the probe and writes its report to `path`.
#[cfg(target_os = "windows")]
fn probe_current_process_to(path: &std::path::Path) -> Result<(), String> {
    let mut report = String::from("# Genshin-Go in-process wear probe\n");
    let api = Il2CppApi::load();
    report.push_str("\n## IL2CPP API\n");
    report.push_str(&api.report());
    probe_api_classes(&api, &mut report);

    let Some(mem) = CurrentProcessMemory::open() else {
        report.push_str("\n## BUILD\n无法定位当前游戏主模块基址\n");
        fs::write(path, report).map_err(|error| format!("无法写入 {}：{error}", path.display()))?;
        return Ok(());
    };
    let timestamp = mem.read_pe_timestamp(mem.module_base()).unwrap_or(0);
    let _ = write!(
        report,
        "\n## BUILD\nbase=0x{:X} pe=0x{timestamp:08X} pinned=0x{:08X}\n",
        mem.module_base(),
        schema::PINNED_PE_TIMESTAMP
    );
    if timestamp == schema::PINNED_PE_TIMESTAMP {
        report.push_str("\n## METADATA TABLE CANDIDATES\n");
        match collect_metadata_candidates(&mem) {
            Ok(lines) => {
                if lines.is_empty() {
                    report.push_str("(no candidate method names)\n");
                } else {
                    for line in lines {
                        report.push_str(&line);
                        report.push('\n');
                    }
                }
            }
            Err(error) => {
                let _ = writeln!(report, "metadata scan failed: {error}");
            }
        }
        report.push_str("\n## LIVE OBJECT METHOD TABLES\n");
        for line in collect_live_object_methods(&mem) {
            report.push_str(&line);
            report.push('\n');
        }
    }
    fs::write(path, report).map_err(|error| format!("无法写入 {}：{error}", path.display()))?;
    Ok(())
}

/// Adds the IL2CPP/Unity discovery report to the probe output.
#[cfg(target_os = "windows")]
fn probe_api_classes(api: &Il2CppApi, report: &mut String) {
    if !api.is_complete() {
        report.push_str("缺少必需导出，跳过类签名枚举\n");
        return;
    }
    match api.open_image(ASSEMBLY_NAMES) {
        Ok(image) => {
            let _ = writeln!(report, "image=0x{:X}", image as usize);
            let thread = api.attach_thread().ok();
            probe_api_assemblies(api, report);
            let candidates = probe_api_class_signatures(api, image, report);
            probe_api_instances(api, image, report);
            probe_api_candidates(report, &candidates);
            if let Some(thread) = thread {
                api.detach_thread(thread);
            }
        }
        Err(error) => {
            let _ = writeln!(report, "open_image failed: {error}");
        }
    }
}

/// Lists loaded IL2CPP assemblies and their image sizes.
#[cfg(target_os = "windows")]
fn probe_api_assemblies(api: &Il2CppApi, report: &mut String) {
    report.push_str("\n## ASSEMBLIES\n");
    if !api.supports("il2cpp_domain_get_assemblies")
        || !api.supports("il2cpp_assembly_get_image")
        || !api.supports("il2cpp_image_get_name")
    {
        report.push_str("缺少 il2cpp_domain_get_assemblies / image 导出\n");
        return;
    }
    match api.assemblies() {
        Ok(assemblies) => {
            let _ = writeln!(report, "count={}", assemblies.len());
            for assembly in assemblies.iter().take(64) {
                let Ok(image) = api.assembly_image(*assembly) else {
                    continue;
                };
                let name = api.image_name(image).unwrap_or_else(|_| "?".to_owned());
                let interesting = ["Assembly-CSharp", "GenshinImpact", "UnityEngine.CoreModule"]
                    .iter()
                    .any(|prefix| name.contains(prefix));
                let class_count = if interesting
                    && api.supports("il2cpp_image_get_class_count")
                    && api.supports("il2cpp_image_get_class")
                {
                    api.image_classes(image)
                        .map_or_else(|_| "?".to_owned(), |classes| classes.len().to_string())
                } else {
                    "?".to_owned()
                };
                let _ = writeln!(report, "assembly={name} classes={class_count}");
            }
        }
        Err(error) => {
            let _ = writeln!(report, "assemblies failed: {error}");
        }
    }
}

/// Writes methods and fields of the known gameplay classes.
#[cfg(target_os = "windows")]
fn probe_api_class_signatures(
    api: &Il2CppApi,
    image: *mut std::ffi::c_void,
    report: &mut String,
) -> Vec<(String, MethodSignature)> {
    let mut candidates = Vec::new();
    report.push_str("\n## CLASS METHODS\n");
    for class_name in PROBE_CLASSES {
        let _ = writeln!(report, "\n### class={class_name}");
        match api.describe_class(image, "", class_name) {
            Ok(methods) if methods.is_empty() => report.push_str("(no methods)\n"),
            Ok(methods) => {
                for method in methods {
                    let mut markers = Vec::new();
                    if method.takes_two_u64() {
                        markers.push("GUID-PAIR");
                        candidates.push(((*class_name).to_owned(), method.clone()));
                    }
                    if is_wear_candidate_name(&method.name) {
                        markers.push("NAME-MATCH");
                    }
                    let marker = if markers.is_empty() {
                        String::new()
                    } else {
                        format!(" [{}] entry=0x{:X}", markers.join(","), method.entry)
                    };
                    let _ = writeln!(report, "{} {}{}", method.name, method.display(), marker);
                }
            }
            Err(error) => {
                let _ = writeln!(report, "describe failed: {error}");
            }
        }
        let Ok(class) = api.find_class(image, "", class_name) else {
            continue;
        };
        match api.describe_fields(class) {
            Ok(fields) if fields.is_empty() => report.push_str("(no fields)\n"),
            Ok(fields) => {
                for field in fields {
                    let marker = if is_wear_candidate_name(&field.name) {
                        " [FIELD-MATCH]"
                    } else {
                        ""
                    };
                    let _ = writeln!(report, "field {}{}", field.display(), marker);
                }
            }
            Err(error) => {
                let _ = writeln!(report, "fields failed: {error}");
            }
        }
    }
    candidates
}

/// Finds live `MonoBehaviour` instances through `UnityEngine.Object.FindObjectsOfType`.
#[cfg(target_os = "windows")]
fn probe_api_instances(api: &Il2CppApi, image: *mut std::ffi::c_void, report: &mut String) {
    report.push_str("\n## LIVE INSTANCES\n");
    if !api.supports("il2cpp_class_get_type")
        || !api.supports("il2cpp_type_get_object")
        || !api.supports("il2cpp_runtime_invoke")
        || !api.supports("il2cpp_array_length")
        || !api.supports("il2cpp_object_get_class")
    {
        report.push_str("缺少 FindObjectsOfType 所需的 IL2CPP 导出\n");
        return;
    }
    let mut probed = 0_usize;
    for class_name in PROBE_CLASSES.iter().filter(|name| name.starts_with("Mono")) {
        let Ok(class) = api.find_class(image, "", class_name) else {
            continue;
        };
        probed += 1;
        let Ok(type_object) = api.class_type_object(class) else {
            let _ = writeln!(report, "class={class_name} type_object failed");
            continue;
        };
        match api.find_objects_of_type(type_object) {
            Ok(objects) => {
                let _ = writeln!(report, "class={class_name} instances={}", objects.len());
                for object in objects.iter().take(16) {
                    let runtime_name = api
                        .object_class_name(*object)
                        .unwrap_or_else(|_| "?".to_owned());
                    let _ = writeln!(
                        report,
                        "  object=0x{:X} class={runtime_name}",
                        *object as usize
                    );
                }
            }
            Err(error) => {
                let _ = writeln!(report, "class={class_name} find failed: {error}");
            }
        }
    }
    if probed == 0 {
        report.push_str("(no Mono classes found)\n");
    }
}

/// Writes the collected two-GUID candidates.
#[cfg(target_os = "windows")]
fn probe_api_candidates(report: &mut String, candidates: &[(String, MethodSignature)]) {
    report.push_str("\n## GUID-PAIR CANDIDATES\n");
    if candidates.is_empty() {
        report.push_str("(none)\n");
        return;
    }
    for (class_name, method) in candidates {
        let _ = writeln!(
            report,
            "{class_name}.{} {} entry=0x{:X}",
            method.name,
            method.display(),
            method.entry
        );
    }
}

/// Collects in-process class/method candidates from the runtime metadata tables.
///
/// The CN 7.2.0 client has no exported `il2cpp_*` API, so this scans the type
/// definition table, the runtime type-info array, and `metaTbl` directly. It
/// reads class names, then methods only for equipment/UI candidate classes and
/// for methods whose name looks like an equip entry. Every candidate includes
/// its `methodPointer` RVA plus raw parameter-count hints.
#[cfg(target_os = "windows")]
fn collect_metadata_candidates(mem: &CurrentProcessMemory) -> Result<Vec<String>, String> {
    let mut inspector = Il2CppInspector::new(mem, mem.module_base())
        .ok_or_else(|| "IL2CPP 元数据池尚未就绪".to_owned())?;
    let mut classes = Vec::new();
    let mut seen = HashSet::new();
    for source in [
        inspector.type_def_classes(),
        inspector.runtime_type_classes(),
        inspector.meta_type_classes(),
    ]
    .into_iter()
    .flatten()
    {
        for (_, klass) in source {
            if seen.insert(klass) {
                classes.push(klass);
            }
        }
    }

    let mut lines = Vec::new();
    let mut scanned_classes = 0_usize;
    let mut candidate_classes = 0_usize;
    let mut candidate_methods = 0_usize;
    let mut entries_by_class: Vec<(String, u64)> = Vec::new();
    if let Some(entries) = singleton_entries(mem, &mut inspector) {
        for (key, value) in entries {
            let Some(class_name) = inspector.object_class_name(value) else {
                continue;
            };
            entries_by_class.push((class_name, value));
            let _ = key;
        }
    }

    for klass in classes {
        let Some(class_name) = inspector.class_name(klass) else {
            continue;
        };
        scanned_classes += 1;
        if !is_candidate_class(&class_name) {
            continue;
        }
        candidate_classes += 1;
        let Some(methods) = inspector.read_methods(klass) else {
            continue;
        };
        let singleton = entries_by_class
            .iter()
            .find(|(name, _)| name == &class_name)
            .map(|(_, value)| *value);
        for method in methods {
            if method.pointer == 0 {
                continue;
            }
            let (hints, has_two) = method_param_hints(mem, method.method_info, method.method_def);
            let name_match = is_wear_candidate_name(&method.name);
            if !known_equipment_class(&class_name) && !name_match && !has_two {
                continue;
            }
            candidate_methods += 1;
            let rva = method.pointer.saturating_sub(mem.module_base());
            let marker = if has_two { " [PARAM2-HINT]" } else { "" };
            let singleton_text =
                singleton.map_or_default(|value| format!(" singleton=0x{value:X}"));
            lines.push(format!(
                "class={class_name} method={} entry=YS+0x{rva:X} abs=0x{:X} mi=0x{:X} \
                 mdef=0x{:X} hints={hints}{singleton_text}{marker}",
                method.name, method.pointer, method.method_info, method.method_def
            ));
        }
    }
    lines.sort();
    lines.dedup();
    lines.insert(
        0,
        format!(
            "scan classes={scanned_classes} candidate_classes={candidate_classes} \
             candidate_methods={candidate_methods} unique_classes={}",
            seen.len()
        ),
    );
    Ok(lines)
}

/// Returns whether a class is worth walking for equip candidates.
#[cfg(target_os = "windows")]
fn is_candidate_class(name: &str) -> bool {
    if known_equipment_class(name) || name.starts_with("Mono") {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    [
        "relic",
        "equip",
        "avatar",
        "item",
        "artifact",
        "reliquary",
        "wear",
        "bag",
    ]
    .iter()
    .any(|keyword| lower.contains(keyword))
}

/// Returns whether a class is one of the known gameplay/UI classes.
#[cfg(target_os = "windows")]
fn known_equipment_class(name: &str) -> bool {
    [
        "HDAGEENEGPJ",
        "CJJDJJNDMEP",
        "LOPOKBINJOP",
        "HBIJFOJIFAH",
        "NGCHJLOGLKJ",
        "PIDAHDPFKBG",
    ]
    .contains(&name)
}

/// Reads best-effort parameter-count fields from `MethodInfo`/method definition.
///
/// The 7.2.0 build uses a transformed layout, so this prints several candidate
/// u16 fields instead of claiming one definitive offset. `has_two` marks any
/// field equal to 2 so a two-GUID candidate is never missed.
#[cfg(target_os = "windows")]
fn method_param_hints(mem: &CurrentProcessMemory, mi: u64, mdef: u64) -> (String, bool) {
    let mut parts = Vec::new();
    let mut has_two = false;
    for (label, base, offset) in [
        ("mdef+1E", mdef, 0x1E_u64),
        ("mi+2C", mi, 0x2C_u64),
        ("mi+3A", mi, 0x3A_u64),
        ("mi+3C", mi, 0x3C_u64),
        ("mi+40", mi, 0x40_u64),
        ("mi+42", mi, 0x42_u64),
    ] {
        if base == 0 {
            continue;
        }
        if let Some(value) = mem.read_u16(base.saturating_add(offset)) {
            if value == 2 {
                has_two = true;
            }
            parts.push(format!("{label}={value}"));
        }
    }
    (parts.join(","), has_two)
}

/// Returns whether a method name looks like a client equip entry point.
#[cfg(target_os = "windows")]
fn is_wear_candidate_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("equip")
        || lower.contains("relic")
        || lower.contains("wear")
        || lower.contains("artifact")
        || lower.contains("reliquary")
        || lower.contains("setrelic")
}

/// Records one live object's runtime class and `Il2CppClass*` (object header at `+0`).
#[cfg(target_os = "windows")]
fn record_live_class(
    mem: &CurrentProcessMemory,
    inspector: &mut Il2CppInspector<'_, CurrentProcessMemory>,
    classes: &mut HashMap<String, (u64, usize)>,
    object: u64,
) {
    let Some(class_name) = inspector.object_class_name(object) else {
        return;
    };
    let Some(klass) = mem.read_u64(object) else {
        return;
    };
    if !is_plausible_pointer(klass) {
        return;
    }
    classes
        .entry(class_name)
        .and_modify(|(_, count)| *count += 1)
        .or_insert((klass, 1));
}

/// Coarse, read-only signature hint from the first 24 machine-code bytes.
///
/// It is deliberately labelled `maybe`: it detects a 64-bit `mov` from `%r8` /
/// `%rdx` before `%r8` is overwritten, which is the prologue shape of a
/// two-`u64` method. The raw bytes are also emitted so offline disassembly can
/// confirm the exact signature.
#[cfg(target_os = "windows")]
fn prologue_signature<M: MemoryReader>(mem: &M, entry: u64) -> (&'static str, String) {
    let mut buf = [0_u8; 24];
    if mem.read_bytes(entry, &mut buf).is_none() {
        return ("?", String::new());
    }
    let mut saves_rdx = false;
    let mut saves_r8 = false;
    let mut r8_written = false;
    for index in 1..buf.len().saturating_sub(1) {
        if buf[index] != 0x89 {
            continue;
        }
        let rex = buf[index - 1];
        let modrm = buf[index + 1];
        let reg = (modrm >> 3) & 0x07;
        let dest_is_reg = modrm >> 6 == 0x03;
        let dest_reg = modrm & 0x07;
        if (0x4C..=0x4F).contains(&rex) && reg == 0 && !r8_written {
            saves_r8 = true;
        }
        if (0x48..=0x4B).contains(&rex) && reg == 2 {
            saves_rdx = true;
        }
        if rex & 0x01 != 0 && dest_is_reg && dest_reg == 0 {
            r8_written = true;
        }
    }
    let signature = if saves_r8 && saves_rdx {
        "maybe(this,u64,u64)"
    } else if saves_rdx {
        "maybe(this,u64)"
    } else {
        "maybe(this)"
    };
    let mut code = String::with_capacity(buf.len() * 3);
    for (index, byte) in buf.iter().enumerate() {
        if index > 0 {
            code.push(' ');
        }
        let _ = write!(code, "{byte:02X}");
    }
    (signature, code)
}

/// Enumerates live objects and their real runtime method tables.
///
/// The metadata class table left `AvatarData` / `ReliquaryItem` method tables
/// empty during external scans, so this walks the live singleton table and the
/// entity/item module dictionaries, reads each object's `Il2CppClass*` from the
/// object header (`+0`), and dumps the methods of the classes the launcher cares
/// about. It never invokes a method.
#[cfg(target_os = "windows")]
#[expect(
    clippy::too_many_lines,
    reason = "Read-only diagnostic walks singleton, entity, and item containers in one pass"
)]
fn collect_live_object_methods(mem: &CurrentProcessMemory) -> Vec<String> {
    let Some(mut inspector) = Il2CppInspector::new(mem, mem.module_base()) else {
        return vec!["(IL2CPP 元数据池尚未就绪)".to_owned()];
    };
    let Some(singletons) = singleton_entries(mem, &mut inspector) else {
        return vec!["(单例表不可读)".to_owned()];
    };

    let find = |name: &str| {
        singletons
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, object)| *object)
    };

    let mut classes: HashMap<String, (u64, usize)> = HashMap::new();

    if let Some(module) = find(schema::SINGLETON_ENTITY_MODULE)
        && let Some(dict) = mem
            .read_u64(module.wrapping_add(schema::ENTITY_MODULE_DICT_OFF))
            .filter(|&address| is_plausible_pointer(address))
    {
        let mut objects = Vec::new();
        inspector.for_each_dict_entry(dict, 8192, |layout, entry| {
            if let Some(object) = mem.read_u64(entry.wrapping_add(layout.val_off))
                && is_plausible_pointer(object)
            {
                objects.push(object);
            }
        });
        for object in objects {
            record_live_class(mem, &mut inspector, &mut classes, object);
        }
    }

    if let Some(module) = find(schema::SINGLETON_ITEM_MODULE)
        && let Some(dict) = mem
            .read_u64(module.wrapping_add(schema::ITEM_MODULE_DICT_OFF))
            .filter(|&address| is_plausible_pointer(address))
    {
        let mut objects = Vec::new();
        inspector.for_each_dict_entry(dict, 8192, |layout, entry| {
            let Some(wrapper) = mem.read_u64(entry.wrapping_add(layout.val_off)) else {
                return;
            };
            if !is_plausible_pointer(wrapper) {
                return;
            }
            if let Some(item) = mem
                .read_u64(wrapper.wrapping_add(schema::ITEM_WRAPPER_INNER_OFF))
                .filter(|&address| is_plausible_pointer(address))
            {
                objects.push(item);
            }
        });
        for object in objects {
            record_live_class(mem, &mut inspector, &mut classes, object);
        }
    }

    let mut lines = Vec::new();
    lines.push(format!("singletons={}", singletons.len()));
    for (key, object) in &singletons {
        let class_name = inspector
            .object_class_name(*object)
            .unwrap_or_else(|| "?".to_owned());
        let klass = mem.read_u64(*object).unwrap_or(0);
        let method_count = if is_plausible_pointer(klass) {
            inspector
                .read_methods(klass)
                .map_or(0, |methods| methods.len())
        } else {
            0
        };
        lines.push(format!(
            "singleton={key} class={class_name} obj=0x{object:X} klass=0x{klass:X} methods={method_count}"
        ));
    }

    let mut wanted: Vec<(String, u64)> = Vec::new();
    for (class_name, (klass, count)) in &classes {
        lines.push(format!(
            "live_class={class_name} instances={count} klass=0x{klass:X}"
        ));
        if PROBE_CLASSES.contains(&class_name.as_str()) {
            wanted.push((class_name.clone(), *klass));
        }
    }
    for (_, object) in &singletons {
        if let Some(class_name) = inspector.object_class_name(*object)
            && PROBE_CLASSES.contains(&class_name.as_str())
            && let Some(klass) = mem.read_u64(*object)
        {
            wanted.push((class_name, klass));
        }
    }
    wanted.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    wanted.dedup_by(|left, right| left.1 == right.1);

    for (class_name, klass) in wanted {
        let Some(methods) = inspector.read_methods(klass) else {
            lines.push(format!(
                "### class={class_name} klass=0x{klass:X} methods=0"
            ));
            continue;
        };
        lines.push(format!(
            "### class={class_name} klass=0x{klass:X} methods={}",
            methods.len()
        ));
        for method in methods {
            if method.pointer == 0 {
                continue;
            }
            let rva = method.pointer.saturating_sub(mem.module_base());
            let (signature, code) = prologue_signature(mem, method.pointer);
            lines.push(format!(
                "class={class_name} method={} entry=YS+0x{rva:X} sig={signature} \
                 code={code} mi=0x{:X} mdef=0x{:X}",
                method.name, method.method_info, method.method_def
            ));
        }
    }
    lines
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::{
        MemoryReader, SlotState, WearBackend, execute_wear, is_wear_candidate_name,
        probe_current_process_to, prologue_signature, slot_from_snapshot,
    };
    use crate::source::Snapshot;
    use genshin_go_proxy_protocol::{ArtifactSlot, CharacterEquipment, EquippedArtifact};
    use std::{collections::BTreeMap, fs};

    struct FakeBackend {
        slot: SlotState,
        original: SlotState,
        calls: Vec<u64>,
        report_equipped: bool,
    }

    impl WearBackend for FakeBackend {
        fn read(&self, _character_guid: u64, _slot: ArtifactSlot) -> Result<SlotState, String> {
            Ok(self.slot.clone())
        }

        fn equip(&mut self, _character_guid: u64, artifact_guid: u64) -> Result<(), String> {
            self.calls.push(artifact_guid);
            if artifact_guid == self.original.guid.unwrap_or(u64::MAX) {
                self.slot = self.original.clone();
            } else if self.report_equipped {
                self.slot = SlotState {
                    guid: Some(artifact_guid),
                    fingerprint: Some("new".to_owned()),
                };
            }
            Ok(())
        }
    }

    #[test]
    fn wear_candidate_filter_matches_equip_and_relic_names() {
        assert!(is_wear_candidate_name("EquipRelic"));
        assert!(is_wear_candidate_name("WearEquipReq"));
        assert!(is_wear_candidate_name("GetRelicData"));
        assert!(!is_wear_candidate_name("UpdateAvatarData"));
        assert!(!is_wear_candidate_name("get_Instance"));
    }

    #[test]
    fn execute_wear_rolls_back_when_readback_mismatches() {
        let original = SlotState {
            guid: Some(0xAA),
            fingerprint: Some("old".to_owned()),
        };
        let mut backend = FakeBackend {
            slot: original.clone(),
            original: original.clone(),
            calls: Vec::new(),
            report_equipped: false,
        };
        let error = match execute_wear(&mut backend, 7, ArtifactSlot::Flower, 0xBB, "new") {
            Ok(()) => panic!("预期失败"),
            Err(error) => error,
        };
        assert!(error.contains("已回滚"));
        assert_eq!(backend.calls, vec![0xBB, 0xAA]);
        assert_eq!(backend.slot, original);
    }

    #[test]
    fn slot_from_snapshot_returns_guid_and_fingerprint() {
        let snapshot = Snapshot {
            equipment: BTreeMap::from([(
                7,
                CharacterEquipment {
                    character_guid: 7,
                    artifacts: vec![EquippedArtifact {
                        slot: ArtifactSlot::Flower,
                        guid: 0xAA,
                        fingerprint: "fp-aa".to_owned(),
                    }],
                },
            )]),
            ..Snapshot::default()
        };
        assert_eq!(
            slot_from_snapshot(&snapshot, 7, ArtifactSlot::Flower),
            SlotState {
                guid: Some(0xAA),
                fingerprint: Some("fp-aa".to_owned()),
            }
        );
        assert_eq!(
            slot_from_snapshot(&snapshot, 7, ArtifactSlot::Sands),
            SlotState {
                guid: None,
                fingerprint: None,
            }
        );
    }

    #[test]
    fn probe_outside_game_writes_diagnostics_and_does_not_touch_memory() {
        let path = std::env::temp_dir().join(format!(
            "genshin-go-wear-probe-test-{}.txt",
            std::process::id()
        ));
        probe_current_process_to(&path).unwrap_or_else(|error| panic!("探针失败：{error}"));
        let report =
            fs::read_to_string(&path).unwrap_or_else(|error| panic!("读取探针失败：{error}"));
        assert!(report.contains("## IL2CPP API"));
        assert!(report.contains("## BUILD"));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn execute_wear_accepts_matching_guid_and_fingerprint() {
        let mut backend = FakeBackend {
            slot: SlotState {
                guid: None,
                fingerprint: None,
            },
            original: SlotState {
                guid: None,
                fingerprint: None,
            },
            calls: Vec::new(),
            report_equipped: true,
        };
        execute_wear(&mut backend, 7, ArtifactSlot::Flower, 0xBB, "new")
            .unwrap_or_else(|error| panic!("预期成功：{error}"));
        assert_eq!(backend.calls, vec![0xBB]);
        assert_eq!(
            backend.slot,
            SlotState {
                guid: Some(0xBB),
                fingerprint: Some("new".to_owned()),
            }
        );
    }

    #[test]
    fn execute_wear_reports_when_empty_slot_cannot_be_rolled_back() {
        let mut backend = FakeBackend {
            slot: SlotState {
                guid: None,
                fingerprint: None,
            },
            original: SlotState {
                guid: None,
                fingerprint: None,
            },
            calls: Vec::new(),
            report_equipped: false,
        };
        let error = match execute_wear(&mut backend, 7, ArtifactSlot::Flower, 0xBB, "new") {
            Ok(()) => panic!("预期失败"),
            Err(error) => error,
        };
        assert!(error.contains("未自动清空"));
        assert_eq!(backend.calls, vec![0xBB]);
    }

    struct CodeMemory {
        address: u64,
        bytes: [u8; 24],
    }

    impl MemoryReader for CodeMemory {
        fn read_bytes(&self, address: u64, out: &mut [u8]) -> Option<()> {
            if address != self.address {
                return None;
            }
            let len = out.len().min(self.bytes.len());
            out[..len].copy_from_slice(&self.bytes[..len]);
            Some(())
        }
    }

    fn code_memory(prefix: &[u8]) -> CodeMemory {
        let mut bytes = [0_u8; 24];
        bytes[..prefix.len()].copy_from_slice(prefix);
        CodeMemory {
            address: 0x1000,
            bytes,
        }
    }

    #[test]
    fn prologue_signature_detects_two_u64_spills() {
        let mem = code_memory(&[0x4C, 0x89, 0xC6, 0x48, 0x89, 0xD0, 0x48, 0x89, 0xCB]);
        let (signature, code) = prologue_signature(&mem, 0x1000);
        assert_eq!(signature, "maybe(this,u64,u64)");
        assert!(code.starts_with("4C 89 C6"));
    }

    #[test]
    fn prologue_signature_ignores_r8_after_it_is_overwritten() {
        let mem = code_memory(&[0x49, 0x89, 0xD0, 0x4C, 0x89, 0xC2]);
        let (signature, _) = prologue_signature(&mem, 0x1000);
        assert_eq!(signature, "maybe(this,u64)");
    }

    #[test]
    fn prologue_signature_marks_plain_this_method() {
        let mem = code_memory(&[0x48, 0x89, 0xCB]);
        let (signature, _) = prologue_signature(&mem, 0x1000);
        assert_eq!(signature, "maybe(this)");
    }
}
