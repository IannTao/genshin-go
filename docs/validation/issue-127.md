# #127 注入 DLL 内调用游戏换装函数（进程内实现）验证记录

验证日期：2026-12-06。验证对象：国服官服原神 `7.2.0` 客户端（`YuanShen.exe`，PE `TimeDateStamp=0x6AD886FB`）与第一方游戏内代理 `genshin-go-agent`。本轮完成**进程内只读探针与调用框架**，但未获得可调用的换装入口，未执行任何真实换装；#127 保持打开。

> 安全声明：本轮只读取本机已安装的游戏文件、`%TEMP%` 下既有的只读扫描产物与 ETW 跟踪，以及本地参考工具 `ApiServer.dll` 的静态字符串/RTTI。本轮没有在运行中的游戏进程内执行探针或换装调用；代码实现的探针只调用只读的 IL2CPP 元数据接口与 Unity `FindObjectsOfType` 查询，不写内存、不构造换装参数。没有 `WriteProcessMemory`、没有联网、没有修改账号数据，也没有把第三方二进制打包进仓库。真实换装调用仍需老板明确同意的真机窗口。

## 结论摘要

- **GameAssembly 导出 IL2CPP API 的假设不成立**：7.2.0 没有独立的 `GameAssembly.dll`；`YuanShen.exe` 是约 450 MB 的单体镜像，IL2CPP 代码在名为 `il2cpp` 的 PE 段（`VirtualSize=0x136A2AD0`，约 325 MB）。`YuanShen.exe` 的 PE 导出表只有 `AmdPowerXpressRequestHighPerformance`、`D3D12SDKPath`、`D3D12SDKVersion`、`NvOptimusEnablement` 四个符号，没有 `il2cpp_*`；`mhypbase.dll` 与 `rtlbase.dll` 也没有 `il2cpp_*` 导出。
- **参考工具确实在进程内使用完整 IL2CPP API**：本地 `ApiServer.dll` 解包后包含 `il2cpp_domain_get`、`il2cpp_class_from_name`、`il2cpp_class_get_methods`、`il2cpp_resolve_icall`、`il2cpp_runtime_invoke`、`il2cpp_thread_attach` 等名称表，并有 `Avatar::SetRelic(unsigned __int64, unsigned __int64) -> bool` 的 RTTI。它通过 `SetWindowsHookEx` 注入游戏线程，内部用 oatpp 提供 `http://localhost:27115`，换装接口为 `PUT /avatar/{guid}/equip`，请求体 `{"relicGuid": ...}`。这支持“两个 GUID 的进程内调用”方向，但不能作为第一方入口地址证据；二进制未随仓库分发。
- **代理侧已按 Unity/IL2CPP 标准做法实现进程内探针**：首次真实穿戴时，代理在当前进程内解析 `il2cpp_*` 导出，枚举程序集/image，按类输出方法签名（参数、返回、静态标记）与字段偏移，并调用 `UnityEngine.Object.FindObjectsOfType(System.Type)` 获取圣遗物弹窗/槽位等 `MonoBehaviour` 活实例；结果写入 `%TEMP%\genshin_go_wear_probe.txt`。探针只读，不调用候选换装方法；API 不可用时回退到运行时元数据表。
- **调用路径已接入但仍失败关闭**：`agent/src/live/wear.rs` 的 `equip` 已改为“读取当前部位 → 调用已验证入口 → 立即只读复核 → 必要时回滚”的通用流程，`VERIFIED_WEAR_ENTRIES` 为空时逐件返回明确失败。只有探针与实机实验确认类、方法、参数、线程要求后，才允许把入口写入该表。
- **未执行最小调用实验**：当前游戏未运行，且本会话没有管理员权限/注入窗口；按安全边界不在老板未同意的窗口内调用内部方法，也不自行弹 UAC。ETW 跟踪（PID `29920`，81.3 秒，1.37M 个 YuanShen 样本）没有捕获到换装动作：`ApiServer.dll` 未加载，`HDAGEENEGPJ` 等方法没有出现在栈中，无法据此确认入口。

## 静态证据：IL2CPP API 不可由 PE 导出表获得

| 检查 | 实测 |
|---|---|
| 游戏目录 | `C:\Program Files\Genshin Impact\Genshin Impact Game` |
| `GameAssembly.dll` | 不存在 |
| `YuanShen.exe` | 450,927,000 字节；PE `TimeDateStamp=0x6AD886FB` |
| `YuanShen.exe` 导出 | 仅 `AmdPowerXpressRequestHighPerformance`、`D3D12SDKPath`、`D3D12SDKVersion`、`NvOptimusEnablement` |
| `YuanShen.exe` 段 | `.text` RVA `0x1000`；`il2cpp` RVA `0x6D2B000`、`VirtualSize=0x136A2AD0`、`RawDataSize=325,725,184` |
| `mhypbase.dll` / `rtlbase.dll` 导出 | 各自 1 个名称（非 `il2cpp_*`） |
| `global-metadata.dat` | 83,644,188 字节，头 `4D 48 59 00`（`MHY\0`），非标准 `0xFAB11BAF`，运行时才解密 |
| `.pdata` | 14,342,656 字节；按 `RUNTIME_FUNCTION` 解析得到随机值，文件中的 `.pdata` 已加密/混淆，不能直接做函数边界分析 |

命令与判定：

```text
llvm-readobj --coff-exports YuanShen.exe       -> 4 个非 IL2CPP 符号
llvm-readobj --sections YuanShen.exe           -> il2cpp 段 0x136A2AD0
llvm-strings -n 8 YuanShen.exe | findstr il2cpp_ -> 仅命中 PDB 路径，无 API 名称
```

因此“优先使用 GameAssembly 导出的 IL2CPP API”在本构建上不可用。参考工具的名称表说明这些函数在游戏内部仍然存在，但只能通过运行期解析（例如受保护的 `GetProcAddress` 或特征码）获得；代理探针已经覆盖前者，后者仍需入口地址/特征证据。

## 参考实现 `ApiServer.dll`（只读参考，不打包、不调用）

本地参考工具位于 `C:\Users\tyc\Downloads\Compressed\win-x64\ApiServer.dll`（21,505,408 字节，加壳）。本轮读取了 `%TEMP%` 下既有的只读解包产物 `gg_apiserver_unpacked_fixed.bin`（39,931,904 字节）中的字符串与 RTTI；没有运行、注入或打包该二进制：

- 解包后的只读字符串表包含完整的 IL2CPP API 名称（`il2cpp_domain_get`、`il2cpp_class_from_name`、`il2cpp_class_get_methods`、`il2cpp_resolve_icall`、`il2cpp_runtime_invoke`、`il2cpp_thread_attach` 等）。
- RTTI 中包含：
  - `Avatar::SetRelic(unsigned __int64, unsigned __int64) -> bool`
  - `Avatar::GetAvatarData(unsigned __int64) -> AvatarData`
  - `Avatar::GetRelics(unsigned __int64) -> std::vector<RelicData>`
  - `Avatar::HasRelic(unsigned __int64) -> bool`
  - `Avatar::OnNotify(const MoleMole::Notify*)`
- 解包后的字符串与 oatpp 路由显示其 HTTP 接口：
  - `getAvatarData`
  - `getAvatarRelic`
  - `getRelicExists`
  - `equipRelic`
  - `PUT /avatar/{guid}/equip` + `{"relicGuid": ...}`
- 该 DLL 通过外部工具的 `LoadLibrary` + `GetProcAddress("WndProc")` + `SetWindowsHookEx(WH_CALLWNDPROC)` 注入游戏线程；它自己处理窗口消息/HTTP，不经过游戏服务器协议。

参考结论：**进程内换装确实是“角色 GUID + 实例 GUID”的调用方向**，与 #125 记录的 RTTI 一致；但参考实现是加壳、版本强绑定的第三方二进制，不能提供第一方可直接使用的 RVA、签名或线程契约。本轮没有运行它，也没有把它加入构建。

## 进程内定位方法（Unity/IL2CPP 标准做法）

按老板补充，定位方案从“硬扫偏移”改为优先使用 Unity/IL2CPP 运行时标准能力；代理只作为进程内调用方，不依赖外部进程扫描，也不把混淆名或偏移写死。

| 能力 | 标准 API | 代理用途 |
|---|---|---|
| 域与程序集 | `il2cpp_domain_get`、`il2cpp_domain_get_assemblies`、`il2cpp_domain_assembly_open`、`il2cpp_assembly_get_image`、`il2cpp_image_get_name` | 打开 `Assembly-CSharp`/`GenshinImpact`/`UnityEngine.CoreModule`，列出程序集与 image |
| 类枚举 | `il2cpp_image_get_class_count`、`il2cpp_image_get_class`、`il2cpp_class_from_name`、`il2cpp_class_get_name`、`il2cpp_class_get_namespace` | 按名定位装备模块/UI 类；可用 image 枚举做补充 |
| 方法签名 | `il2cpp_class_get_methods`、`il2cpp_class_get_method_from_name`、`il2cpp_method_get_name`、`il2cpp_method_get_param_count`、`il2cpp_method_get_param`、`il2cpp_method_get_return_type`、`il2cpp_method_get_flags` | 遍历方法，按两个 `System.UInt64` 参数、返回 `Boolean`/`Void`、静态/实例标记筛选 |
| 字段偏移 | `il2cpp_class_get_fields`、`il2cpp_class_get_field_from_name`、`il2cpp_field_get_name`、`il2cpp_field_get_type`、`il2cpp_field_get_offset` | 读取 `equipGuid`/`relicGuid`/`avatarGuid`/`slot` 等字段，替代手写偏移 |
| 活对象 | `il2cpp_class_get_type`、`il2cpp_type_get_object`、`UnityEngine.Object.FindObjectsOfType(System.Type)`（失败时 `UnityEngine.Resources.FindObjectsOfTypeAll(System.Type)`）、`il2cpp_runtime_invoke`、`il2cpp_array_length`、`il2cpp_object_get_class` | 在游戏内找到圣遗物选择/推荐弹窗、装备槽位等 `MonoBehaviour` 实例，再枚举实例类的方法；**不需要外部偏移** |
| 调用 | `il2cpp_thread_attach(il2cpp_domain_get())`、`il2cpp_runtime_invoke`、`il2cpp_thread_detach` | 在附加线程上调用，检查返回的 `Il2CppException*`；异常立即返回失败，不重试 |
| 参数/引用（后续扩展） | `il2cpp_string_new`、`il2cpp_object_new`、`il2cpp_gchandle_new`/`free`、`il2cpp_resolve_icall` | 处理字符串、对象参数与托管引用；当前探针只读，不构造参数 |

### 混淆名与候选筛选

- 方法名可能是 11 位混淆名：先用 `il2cpp_class_get_methods` + `il2cpp_method_get_name` 遍历，再按参数类型/数量、返回类型、静态标记筛选；`[GUID-PAIR]` 表示两个 `System.UInt64` 参数。
- 字段名也可能是混淆名：用 `il2cpp_field_get_offset` 拿到真实运行时偏移，并输出字段名/类型，供人工或下一轮按 `equip/relic/avatar/guid/slot` 语义筛选。
- 对 UI 控制器：用 `FindObjectsOfType(Type)` 找到当前打开的弹窗/槽位实例，枚举该实例的类方法；这比静态猜测类名可靠。
- 对单例模块：保留 `globalStatic` + `SingletonManager` 读取，作为 `FindObjectsOfType` 返回 0 时的对照。
- 所有候选只写入探针报告；`VERIFIED_WEAR_ENTRIES` 仍为空，探针不会调用候选方法。

### 护栏

- `il2cpp_thread_attach` 后再调用，`il2cpp_thread_detach` 收尾；托管异常通过 `Il2CppException*` 转成明确错误，不 panic、不重试。
- `FindObjectsOfType` 只读；探针只对 `Mono*` UI/控制器类调用，失败（类型不是 `UnityEngine.Object`、API 缺失、异常）只记录到探针，不中断其他类。Unity 若要求主线程，当前附加线程上的查询可能返回异常/空结果；这属于下一步主线程调度的范围，不会触发换装。
- 真实调用仍要求：先只读探针 → 人工确认类/方法/参数/线程 → 写入 `VERIFIED_WEAR_ENTRIES` → 老板同意的真机窗口内做单花实验；失败回滚或明确失败。
- 本构建 `il2cpp_*` 是否可由 `GetProcAddress` 解析尚未在实机确认；探针会列出每个导出是否解析，缺失时回退到元数据表并记录。

## 代理实现

### 新增 `agent/src/live/il2cpp_api.rs`

- `Il2CppApi::load()`：对当前主模块与 `GameAssembly.dll` 调用 `GetModuleHandleW` + `GetProcAddress`，收集 `il2cpp_*` 地址与缺失项；候选列表补充 `il2cpp_domain_get_assemblies`、`il2cpp_image_get_*`、`il2cpp_class_get_type`、`il2cpp_type_get_object`、`il2cpp_array_length`、`il2cpp_object_get_class`、字段/方法 flags、`il2cpp_string_new`/`object_new`/`gchandle_*` 等标准 API。
- `is_complete()` / `supports()` / `address()`：判断枚举所需的最小 API 集合，并报告可选的 Unity 发现能力。
- `open_image(&["Assembly-CSharp", "Assembly-CSharp.dll", "GenshinImpact", "GenshinImpact.dll"])`：打开托管程序集并取 image；`UNITY_ASSEMBLIES` 覆盖 `UnityEngine.CoreModule`。
- `assemblies` / `assembly_image` / `image_name` / `image_classes`：枚举程序集与 image 类数量。
- `find_class` / `find_method`：按类名/方法名解析 `MethodInfo*`。
- `describe_class`：通过 `il2cpp_class_get_methods`、`il2cpp_method_get_name`、`il2cpp_method_get_param_count`、`il2cpp_method_get_param`、`il2cpp_method_get_return_type`、`il2cpp_method_get_flags`、`il2cpp_type_get_name` 输出方法名、参数、返回类型与静态标记。
- `describe_fields`：通过 `il2cpp_class_get_fields`、`il2cpp_field_get_name`、`il2cpp_field_get_type`、`il2cpp_field_get_offset` 输出字段名、类型与真实偏移。
- `class_type_object` / `find_objects_of_type` / `object_class_name`：用 `il2cpp_class_get_type` + `il2cpp_type_get_object` + `UnityEngine.Object.FindObjectsOfType(Type)`（或 `Resources.FindObjectsOfTypeAll(Type)`）拿到活对象，再用 `il2cpp_array_length`/`il2cpp_object_get_class` 读取。
- `attach_thread` / `detach_thread` / `invoke`：为已验证入口准备线程附加、参数数组与托管异常检查。
- 单元测试：识别 `(System.UInt64, System.UInt64)` 的 GUID 对签名。

### 修改 `agent/src/live/wear.rs`

- 首次真实穿戴不再只写旧的候选方法表，而是运行进程内探针，输出到 `%TEMP%\genshin_go_wear_probe.txt`：
  - `## IL2CPP API`：每个导出是否解析、地址、缺失项；
  - `## ASSEMBLIES`：已加载程序集、image 名与类数量；
  - `## BUILD`：主模块基址、PE、钉死 PE；
  - `## CLASS METHODS`：探针类的全部方法签名与字段偏移，`(System.UInt64, System.UInt64)` 标记为 `[GUID-PAIR]` 并附 `entry=0x...`（运行时方法入口，供反汇编），名字/字段命中标记 `[NAME-MATCH]`/`[FIELD-MATCH]`；
  - `## LIVE INSTANCES`：对每个探针类调用 `FindObjectsOfType`，输出活对象指针与运行时类名；
  - `## GUID-PAIR CANDIDATES`：汇总所有双 GUID 候选，供下一轮实机定位；
  - `## METADATA TABLE CANDIDATES`：API 不可用时的运行时方法表回退结果。
- `VERIFIED_WEAR_ENTRIES` 是唯一的调用白名单，当前为空。没有实机证据就不构造 `VerifiedWearEntry`，因此不会调用游戏方法；`ObjectSource` 已支持 `Static`、`Singleton` 与 `LiveInstance`（`FindObjectsOfType` 找到的实例），为下一轮 UI 控制器调用预留。
- 已实现通用 `execute_wear`：调用前读取当前部位（GUID/指纹），调用后重新读取并同时比对目标实例 GUID 与启动器下发的期望指纹；不一致时若原部位有实例则调用原实例回滚，原部位为空则明确报告“未自动清空”，不伪造成功。`GameSource::equip` 与 `live::equip` 已增加 `expected_fingerprint` 参数，由 #85 的逐部位命令透传。
- 离线测试覆盖：GUID 对签名识别、部位状态读取、GUID 与指纹均匹配的成功路径、调用后不一致回滚、空位无法回滚、探针在非游戏进程中的只读输出。

### 未接入的部分

`VerifiedWearEntry` 的字段（类名、方法名、参数数量、静态/单例接收者、程序集）已经能被 `invoke` 使用，但当前构建没有填入任何条目。填入条件见下节。

## 注入后“未连接”排查与修复（2026-12-06 真机窗口）

老板按启动器步骤注入后，首页一直显示「未连接」，但代理实际已注入。排查结果与修复如下：

### 现象与证据

- `YuanShen.exe` 在运行，`\\.\pipe\genshin-go-agent` 存在，说明 `GenshinGoAgent.dll` 已加载。
- 普通（Medium）PowerShell 运行 `proxy_probe.exe` 报 `无法连接游戏内代理管道：拒绝访问 (os error 5)`。
- 进程令牌实测：
  - 游戏：user=`S-1-5-21-...-1001`，integrity=High（`S-1-16-12288`），**token owner=BUILTIN\Administrators（`S-1-5-32-544`）**。
  - 启动器：user 同上，integrity=Medium（`S-1-16-8192`），token owner=用户。
- 旧管道 DACL 是 `D:P(A;;GA;;;OW)(A;;GA;;;SY)`；`OW` 解析为对象 owner，即 **Administrators**，不是当前用户。UAC 过滤后的 Medium 令牌里 Administrators 是 deny-only，因此 Medium 客户端被拒。
- 启动器侧还有第二个独立问题：`WorkbenchRuntime::native()` 把 `game_proxy` 固定为 `NoopGameProxyPort`，生产代码从未实例化 `NamedPipeGameProxyPort`，所以即使 `proxy_probe` 成功，首页也永远显示「未连接」。

### 修复

1. **agent 管道 DACL**（`agent/src/server.rs`）：
   - 运行时用 `GetTokenInformation(TokenUser)` + `ConvertSidToStringSidW` 取出当前用户 SID；
   - DACL 改为显式 `D:P(A;;GA;;;<当前用户 SID>)(A;;GA;;;SY)`，并保留 `S:(ML;;NW;;;ME)` Medium 完整性标签；
   - 不再使用 `OW`，避免高完整性游戏令牌 owner=Administrators 时挡住 Medium 启动器。
2. **启动器真实端口与轮询**（`src/launcher.rs`、`src/game_proxy.rs`、`src/game_proxy/pipe.rs`）：
   - `WorkbenchRuntime::native()` 在 Windows 上创建真实 `NamedPipeGameProxyPort`（连接超时 250ms、请求 2s），失败才回退 Noop；
   - `GameProxyPort` 增加 `refresh` / `poll_events`，`GameProxyAccess` 增加 `status_revision` 信号；
   - `launcher()` 启动 1 秒轮询：`refresh()` + `poll_events(0)`，状态变化会驱动首页状态标签重绘。
3. **验证**：
   - 新 agent（显式用户 SID + Medium 标签）加载后，普通 Medium `proxy_probe` 的错误从 `os error 5` 变为 `os error 231（所有管道实例都在使用中）`：说明 DACL 已放行，只是高完整性启动器已占用唯一实例；
   - 高完整性启动器（PID 10592）运行新代码，首页应显示 **已连接**；
   - 由于 agent 一次只创建一个管道实例，启动器在线时 `proxy_probe` 报 busy 是预期现象，不能作为未连接证据。

### 进程内自解析元数据（IL2CPP 导出不可用时）

真机探针的 `## IL2CPP API` 为 `resolved=0 missing=36 complete=false`，证实 7.2.0 没有可用的 `il2cpp_*` 导出。代理因此改为**在进程内直接解析 #125 已验证的元数据结构**，不再依赖 IL2CPP API：

- 类型定义表：`*(YuanShen + 0x5BC8F18)`，89,746 槽位；
- 运行时类型信息表：`tbl1 = *(YuanShen + 0x5BC8AD8)`，`arr = *(tbl1 + 8)`，`arr + index*0x20 + 0x18`；
- 完整 `metaTbl`：`*(YuanShen + 0x5BC8F10)`，槽位数 = `*(u32*)(*(YuanShen+0x5BC8EE0)+0x8C) + 0xCE67355C`（本机约 69 万）；
- `Il2CppClass`：name `+0x70`、methods `+0x98`、method count `+0xC2`、fields `+0x60`、typedef `+0x58`；
- `MethodInfo`：`methodPointer +0x08`、`method_def +0x30`；名称在 `method_def +0x08`，用 `+0xBAC097F389642A26` 反解。

新增的 `collect_metadata_candidates` 会合并三张表、去重，读取全部类的名称，然后只对以下类读取方法表：
- 已知装备/实体类：`HDAGEENEGPJ`、`CJJDJJNDMEP`、`LOPOKBINJOP`、`HBIJFOJIFAH`、`NGCHJLOGLKJ`、`PIDAHDPFKBG`；
- 类名包含 `relic/equip/avatar/item/artifact/reliquary/wear/bag` 的类；
- 方法名包含 `equip/relic/wear/artifact/reliquary/setrelic` 的方法（即使类名不匹配）。

输出格式（`## METADATA TABLE CANDIDATES`）：

```text
scan classes=... candidate_classes=... candidate_methods=... unique_classes=...
class=HDAGEENEGPJ method=XXXX entry=YS+0x10803600 abs=0x7FF7... mi=0x... mdef=0x... hints=mdef+1E=?,mi+2C=?,... [PARAM2-HINT]
```

- `entry=YS+...` 是 `methodPointer - YuanShen.exe` 基址，可直接用于反汇编；
- `hints` 打印 `MethodInfo`/`method_def` 中多个候选 u16 参数计数字段；7.2.0 布局经过变换，不能只信一个偏移，`[PARAM2-HINT]` 表示至少一个候选字段为 2（可能对应两个 GUID 参数），需结合反汇编确认；
- 原生 `Avatar::SetRelic(u64,u64)->bool` 是 C++ 层函数，不会出现在 IL2CPP 类方法表；这里枚举的是托管层等价装备方法/设备模块方法，作为可调用候选。真正的 `SetRelic` 仍需后续通过反汇编/调用上下文确认。

该扫描是只读的，不调用任何候选方法；由于扫描三类表/类名可能超过 10 秒，启动器按钮可能先显示超时或失败，但代理仍会在后台完成任务并写入文件；以文件时间戳/内容为准。

2026-12-06 20:30 的实机探针输出（旧 agent，未含全类扫描）确认了本构建的 API 情况：

```text
## IL2CPP API
resolved=0 missing=36 complete=false
## BUILD
base=0x7FF709B40000 pe=0x6AD886FB pinned=0x6AD886FB
## METADATA TABLE CANDIDATES
class=Miscs method=GetAvatarEquipPattern entry=0x7FF71CD286D0
class=Miscs method=SelectEquipTargets entry=0x7FF71CD04640
```

这与 #125 的结论一致：导出 API 全部缺失，旧探针只能从单例/已知类名称命中两个只读 Miscs 方法。新的全类扫描 agent 需要重启游戏后加载才能产出 `HDAGEENEGPJ` 等装备类的完整方法候选与 entry RVA。

对同构建的外部方法映射（25,924 个方法）复核得到同样的结论：**全库只有两个方法名含 equip/relic**，均为 `Miscs` 辅助方法：

```text
class=Miscs name=SelectEquipTargets entry=YS+0x131C4640
class=Miscs name=GetAvatarEquipPattern entry=YS+0x131E86D0
```

`HDAGEENEGPJ`（装备/物品模块候选）、`GCGEJOPPGAE`、`OLGAOPDJCBM` 等游戏类的类名与方法名都已混淆（如 `JHPPHDAPKMG`），因此**不能依赖名称过滤**。定位真正等价于 `Avatar::SetRelic(u64,u64)->bool` 的托管方法只能靠：已知装备类归属 + 两个 GUID 参数 hints（`[PARAM2-HINT]`）+ entry RVA 反汇编。进程内扫描会在真机运行时给出这些类的单例地址，务必结合单例确认调用上下文。

### 2026-12-06 20:56 全类扫描实机结果

新 agent（20:44:17 构建）已在真机加载并完成只读扫描：

```text
## BUILD
base=0x7FF709B40000 pe=0x6AD886FB pinned=0x6AD886FB
## METADATA TABLE CANDIDATES
scan classes=123097 candidate_classes=7543 candidate_methods=65 unique_classes=123097
```

- 65 个候选几乎全部来自 `HDAGEENEGPJ`（64 个方法）与 `HBIJFOJIFAH`（1 个 `HGAPJLHBOGA`）。
- `HDAGEENEGPJ` 含未混淆方法名 `ClearOnBackHome`、`Init`、`InitByLocalData`，是 UI 页面生命周期方法，说明它更像装备/背包**界面控制器**，不是 `Avatar` 数据模块；`HBIJFOJIFAH` 同样不是。
- **没有任何 `[PARAM2-HINT]`**。输出中的 `mdef+1E≈17000–20000`、`mi+3A=1744`、`mi+3C=1280` 在各方法间几乎恒定，显然不是参数计数；`mi+2C`、`mi+40` 也不符合 0–5 的元数。结论：当前 `method_param_hints` 的偏移猜测在本构建无效，不能据此判定双参数方法。
- 因此本轮仍**不调用任何候选**。下一步需要：验证 `MethodInfo`/`method_def` 真实布局后再做参数过滤，或改为枚举单例模块的全部方法并带上入口机器码字节，供离线反汇编定位头像装备数据模块。

> 注：外部只读探针在本机 medium 完整性下对高完整性 `YuanShen.exe` 调用 `OpenProcess(PROCESS_VM_READ)` 返回 `os error 5`，因此布局验证必须在进程内（agent）完成，不能再用外部脚本。

### 2026-12-06 21:0x 对 65 个候选的反汇编结论

用 `llvm-objdump` 按稳定 entry RVA（`YS+0x...`）逐个函数反汇编，并用“函数序言是否真实保存 `%r8` / `%rdx`”推断参数形态。只有 4 个函数在序言里出现 `%r8`，且没有一个是 `(u64,u64)`：

| 方法 | RVA | 推断签名 | 证据 |
| --- | --- | --- | --- |
| `DOOOECAJANJ` | `0x10803790` | `(this, int32, int32*)` | `movq %r8,%rsi` 后 `movl $0,(%rsi)`，r8 是输出指针 |
| `HEOPEODMKJP` | `0x10803C60` | `(this, int32, ptr, int32)` | 保存 `%edx` 为 32 位、`%r8` 为指针、`%r9d` 为 int |
| `BJFFLFDFGGC` | `0x10806B20` | `(this, object, object)` | `movq %r8,%r9; movq %rdx,%r8` 后两者都按对象解引用 `+0x10` |
| `PJHKKECAFBI` | `0x10809CB0` | `(this, u64)` 级 | r8 只是 `%rdx` 的临时中转，非入参 |

其余 61 个方法的序言只保存 `%rcx`（`this`）或 `%rcx + %rdx`，即 0/1 参数。结论：**65 个候选里没有一个等价于 `Avatar::SetRelic(u64,u64)->bool`**。`HDAGEENEGPJ` 的调用图指向 `IOHHDBCNLPJ`、`LFEMMJADHPE` 等基类/全局管理器；按 schema 常量它实际是 **ItemModule**（`SINGLETON_ITEM_MODULE`），不是 UI 页面。`Miscs.SelectEquipTargets` 的序言只保存 `%rcx`，实际是 `(this)`，不是双 GUID 方法。

对全量方法映射做同样的序言扫描（12,036 个有效 entry，合并区间反汇编）：真实“第二个参数在 `%r8`”的方法约 1,039 个，其中混淆游戏类约 790 个；按类计数最多的是 `OLGAOPDJCBM`(162)、`KEBLPHHECCI`(58)、`GCGEJOPPGAE`(51)、`InteractionManager`(46) 等。仅凭签名仍然无法唯一确定装备入口，必须结合运行时单例/字段上下文。

因此下一步改为：在 agent 内枚举**所有单例模块类**（类名、单例指针、方法数），并用活对象的 `klass`（对象头 `+0`）枚举 `AvatarData`/`ReliquaryItem` 的真实方法表，对每个方法读取入口前 24 字节做 `%r8/%rdx` 序言判定，输出 `sig=maybe(this,u64,u64)` 等提示与原始机器码字节。这样得到的是“运行时已实例化的模块 + 双 GUID 入口”的交集，才能作为唯一候选。仍不调用、不写内存。

该能力已在 `collect_live_object_methods` 实现（构建 `GenshinGoAgent.dll` 21:18:41，1,107,456 字节），探针新增 `## LIVE OBJECT METHOD TABLES`：

- `singleton=<key> class=<class> obj=0x.. klass=0x.. methods=N`：全部单例键；schema 已确认 `HDAGEENEGPJ=ItemModule`、`PIDAHDPFKBG=EntityModule`、`HBIJFOJIFAH=PlayerModule`、`NGCHJLOGLKJ=TeamModule`，所以 `HDAGEENEGPJ` 不是 UI 页面而是道具模块。
- `live_class=LOPOKBINJOP instances=N klass=0x..`：从 EntityModule 字典按对象头 `klass` 统计到的 `AvatarData` 实例。
- `live_class=CJJDJJNDMEP ...`：从 ItemModule 字典（wrapper `+0x10` 取内层对象）统计到的 `ReliquaryItem` 实例。
- `### class=... klass=... methods=N` 及逐方法 `entry=YS+0x.. sig=.. code=.. mi=.. mdef=..`。

由于游戏正在运行且已加载旧 DLL，新 agent 必须重启游戏才能生效；`target\debug` 中的旧文件被占用，复制会在游戏退出后进行。

### 状态闪烁与无 UI 探针触发

- 状态闪烁根因：旧 `NamedPipeGameProxyPort::refresh()` 每次轮询都 `session.take()` 后重新连接；agent 只创建一个管道实例，重连与 agent 新建实例竞态，遇到 `ERROR_PIPE_BUSY(231)`/超时就把状态重置为「未连接」。
- 修复：`refresh()` 复用现有长连接并在会话上请求 `status()`，只有会话出错才重连；连续 5 次失败才降级「未连接」；启动器请求超时放宽到 10 秒，避免穿戴/探针长请求被误判。
- 无 UI 探针触发：首页「圣遗物预设与游戏内代理」卡片增加 `debug_assertions` 专用的「运行只读穿戴探针（诊断）」按钮。它从 agent 仓库挑一个已装备实例，构造“同实例再穿到同一角色同一部位”的 no-op `WearCommand`；agent 的 `VERIFIED_WEAR_ENTRIES` 为空，只会运行只读探针并返回失败，不产生写入。
- 该按钮只在 debug 启动器出现，release 构建不会包含；不需要独立客户端，避免 `os error 231`，也不需要重启游戏或重建 agent。

### 内置抓包同步失败

首页同时出现「内置抓包同步失败：内置抓包角色记录无效」。这是 `src/roster.rs::validate_characters` 对抓包角色记录的校验失败，属于内置抓包/旧记录链路，与 agent 管道连接和注入无关；本轮不清理、不改写本机数据，等探针完成后再单独处理。

## ETW 动态确认尝试与结果

本轮检查了 `%TEMP%\genshin_go_wear_trace.etl`（2026-12-06 15:43，PID `29920`，81.3 秒，634,388,480 字节）：

- 用 `xperf -a dumper` 流式提取 YuanShen 采样栈：1,376,026 个样本，238,520,496 字节紧凑记录。
- 用 `genshin_go_wear_method_map.txt`（运行时类/方法/入口表）映射到托管方法与原始 RVA；`.pdata` 已加密，无法可靠恢复原生函数边界，因此原生帧只能按 RVA 统计。
- 结果：
  - 跟踪中**没有 `ApiServer.dll` / `RelicService` 的影子**，说明这次不是参考工具换装。
  - `HDAGEENEGPJ`（ItemModule）、`CJJDJJNDMEP`（ReliquaryItem）、`LOPOKBINJOP`（AvatarData）等方法没有出现在采样栈中；说明跟踪期间没有捕获到一次真实的圣遗物换装，或者换装走的是未映射的原生路径。
  - 叶子 RVA 中未出现可解释为“两个 GUID 换装”的短暂热点；24.1 秒与 17.3 秒的短暂原生热点没有伴随装备类方法，不能作为入口证据。
- 结论：这次 ETW 数据**不能**用于确认 `Avatar::SetRelic` 或托管换装方法；没有据此写任何调用。

## 为什么没有做最小调用实验

老板已明确：注入并调用内部方法有反作弊与封号风险，只能在明确同意的真机窗口内执行；本轮的现场条件是：

1. 当前没有运行中的 `YuanShen.exe`（`Get-Process YuanShen` 为空）。
2. 本会话不是管理员；代理注入需要管理员创建挂起进程/远程加载，且本机没有已打包的启动器与 `GenshinGoAgent.dll`。
3. 没有老板当前授权的真机窗口；按约定不自行弹 UAC、不猜测入口写内存。

因此本轮只完成“只读定位 + 调用框架”，没有在运行中的游戏里执行探针或对任何角色/实例执行写入，也没有生成装备备份或改动账号数据；探针代码的 `FindObjectsOfType` 查询本身是只读的，等真机窗口再运行。

## 解除卡点的下一步（需要老板真机窗口）

1. 构建并注入代理：`./scripts/build-agent.ps1 -Release -Destination <启动器目录>`，由启动器以管理员权限启动游戏并加载 `GenshinGoAgent/GenshinGoAgent.dll`。
2. 在游戏内触发一次穿戴（或调用代理的 `wear` 请求），读取 `%TEMP%\genshin_go_wear_probe.txt`：
   - 若 `## IL2CPP API` 显示 `complete=true`，先看 `## ASSEMBLIES` 确认 `Assembly-CSharp`/`UnityEngine.CoreModule` 已打开；
   - 从 `## GUID-PAIR CANDIDATES` 和 `## CLASS METHODS` 找 `[GUID-PAIR]` 方法；打开圣遗物选择/替换弹窗后，`## LIVE INSTANCES` 会给出 `MonoBehaviour` 实例指针与类名；
   - 若仍缺失，记录缺失项，改用受保护 `GetProcAddress`/特征码方案，并保留反汇编证据。
3. 对候选方法做反汇编/调用约定确认：用 `## GUID-PAIR CANDIDATES` 的 `entry=0x...` 减去 `YuanShen.exe` 基址得到 RVA，反汇编确认参数是否为两个 `u64`、返回/异常语义、是否为静态/实例方法、接收者用 `Singleton` 还是 `LiveInstance`（`FindObjectsOfType` 找到的弹窗实例）、是否要求游戏主线程；不确定就不写。
4. 把确认的类名、方法名、参数数量、接收者写入 `VERIFIED_WEAR_ENTRIES`（`ObjectSource::Static`、`Singleton` 或 `LiveInstance`），只对当前角色换一个“花”部位；调用前记录角色/原实例/目标实例 GUID 与指纹，调用后立即只读复核，失败回滚或明确失败。
5. 实机通过后再更新 #85/#86 的穿戴实机项并接入自动换装触发路径；在此之前 #127 保持打开。

### 手动换装进程内调用采样（2026-12-06，待真机）

新增 `agent/src/live/sample.rs`，用于在老板手动换装时定位实际被调用的方法：

- 调试按钮触发 `wear` 请求后，agent 在无已验证入口时启动一个 **30 秒**采样窗口（20ms 一次）。
- 每次枚举本进程其它线程，短暂 `SuspendThread` 后 `GetThreadContext` 读取 `RIP/RSP`，从 `RSP` 向上最多扫描 48 个栈字；采样到的地址先写入**预分配的固定缓冲区**，所有线程恢复后才写入 `HashMap`，避免线程挂起时持有堆锁造成死锁。
- 只统计落在 `YuanShen.exe` 的 `.text` 与 `il2cpp` 可执行区间内的地址；用单例模块的方法表把地址归到最近的 `类.方法`，无法归属时保留 `YS+0x...`。
- 输出 `%TEMP%\genshin_go_call_sample.txt`：
  - `## HOT METHODS`：按出现次数排序（最多 300 条），`NEW` 表示首次出现在 3 秒基线之后；
  - `## NEW DURING WINDOW`：换装窗口内新出现的方法。
- 仍然只读：不调用任何游戏方法、不写游戏内存。

按钮文案改为「开始调用采样 + 只读探针（30 秒）」（需重建启动器；旧启动器上按钮文案不变但功能相同）。操作流程：打开圣遗物替换界面 → 点该按钮 → 30 秒内在游戏里点几次「装备」→ 等文件生成。

#### 第一次采样结果（2026-12-06 21:43:50）

`%TEMP%\genshin_go_call_sample.txt`：`duration_ms=30000 samples=36272 threads=196 unique=910`。结果**没有定位到装备入口**，原因如下：

- 热点几乎都在原生 `.text`/空闲线程栈上（`0x1CBEACE`、`0x56BCE8` 等，均为 `?`），说明 20ms、全 196 线程、含 `.text` 的采样方式被渲染/空闲栈淹没。
- 可翻译的 il2cpp 热点是 `GameManager.Update/LateUpdate`、`LFEMMJADHPE.Tick`、`CameraStateMgr`、`CinemachineBrain`、`Scheduler`、`GCGEJOPPGAE` 的相机/坐标方法；装备窗口里的 `GCGEJOPPGAE` 命中经反汇编确认是相机/位置计算。
- 唯一出现在换装窗口的模块方法是 `OHDINDGBLPP.KAGEOFOJIAN`；反汇编显示它从 `+0xE0` 取 Dictionary、按 `+0x30` 步长查表并返回元素，是**字典 getter**，不是装备 setter。
- 没有任何方法在窗口中表现出写 `AvatarData+0x68` 或调用网络发送的特征。

#### 聚焦版采样（2026-12-06 21:48:23）

为避免上面的噪声，采样器改为：

- 先用一次全线程扫描，选**游戏逻辑线程**：优先选栈里出现 `GameManager.Update`（`0xF428110..0xF42A626`）或 `LFEMMJADHPE.Tick`（`0x117BC600..0x117BCFD0`）最多的线程；没有则选 il2cpp 栈帧最多的线程。
- 之后**只采这一个线程**，2ms 一次，只记录 `il2cpp` 段地址，扫 32 个栈字；基线 2 秒。
- 输出头增加 `logic_thread=<tid>`，其余仍是 `## HOT METHODS` / `## NEW DURING WINDOW`。

这样装备点击（主线程上持续的请求构造/发送）应能在 2ms 粒度下被捕获。需要用一次新的 30 秒窗口验证。

#### 聚焦版第一次采样失败（samples=0）与修复（2026-12-06 21:54:52）

第一次聚焦采样输出 `logic_thread=19292 samples=0 unique=0`。根因有两点：

1. 选线程时把“第一个线程”也当成了候选：如果所有线程在采样瞬间 `managed=0`，`best` 会保留首线程；之后每轮都采到它，自然 0 帧。
2. 即使选对逻辑线程，它大部分时间停在原生 `Present`/等待，栈顶部 32 个字里没有托管帧。

修复：

- 只接受 `managed_frames > 0` 的线程作为候选，按 `logic_frames`、`managed_frames` 排序，最多取 6 个。
- 每轮采样全部候选；若整轮 0 帧，最多每 500ms 重新扫描一次候选。
- 栈扫描从 32 个加深到 **128 个**字，足以越过原生 `Present` 帧到达托管调用者。
- `read_thread_samples` 返回 `Option<usize>`：`None` 表示 `OpenThread`/`SuspendThread`/`GetThreadContext` 失败（线程退出或受保护），与“读到了但没有托管地址”区分开。
- 输出头新增 `candidates= attempts= ok= errors= empty=`，并逐行输出 `candidate=<tid> logic_frames=.. managed_frames=..`，便于判断是选错线程、线程退出还是权限问题。

新构建 `GenshinGoAgent.dll` 21:54:52、1,163,264 字节；35 个 agent 测试通过、clippy 干净。需要再次重启游戏验证。

#### 第二次聚焦采样（2026-12-06，291,218 样本）与主线程修复（22:00:26）

这次数据完整：`candidates=6 attempts=70050 ok=70049 errors=0 empty=1 samples=291218 unique=23`。但 `logic_frames` 全为 0，说明选中的 6 个线程仍是**线程池/协程工作线程**，不是游戏主线程。

- `## NEW DURING WINDOW` 只有 `YS+0x19C0A31B count=657 first_ms=5974` 较显著。反汇编该地址所在函数（起点约 `0x19C0A240`）：比较 `-1/-2`、把参数存到对象 `+0x28/+0x38`、使用 `0x989680`（10,000,000，TimeSpan 每秒 tick 数）与 `0x2710`（10,000 ms）做换算，最后 `movb $0x1,%al` 返回 true——这是 **TimeSpan/计时器换算**，不是装备。
- 最高频 `YS+0x19C304AE count=70049`（每个样本都出现）所在函数通过 `callq *0x18(%r12)` 调委托，并把状态写到对象 `+0x40/+0x48`（`xorb $0x1` 翻转布尔），是**迭代器/协程状态机 MoveNext**的等待点；`0x19C304AE` 及其他高频地址属于工作线程等待栈，不是渲染/物理主循环。

根因：主线程在采样瞬间停在原生 `Present`/等待，128 个栈字内没有托管帧，因此没进候选；候选全是栈顶带 mscorlib 等待帧的工作线程。

修复：

- `select_candidates` 始终把**进程中 TID 最小的线程**（主线程）作为第一候选，即使它当前 `managed=0`；其余按 `logic_frames`/`managed_frames` 取最多 2 个。
- 栈扫描从 128 加深到 **512 个字**（4 KiB），足以越过原生 `Present` 栈帧。
- 输出头新增 `main_thread=<tid>`，候选行用 `main` 标记主线程。

新构建 `GenshinGoAgent.dll` 22:00:26、1,166,336 字节；35 个测试通过、clippy 干净。需要再次重启验证主线程是否被采到。

#### 第三次采样（2026-12-06 22:06，154,711 样本）与 0xF426FB4 结论

头：`main_thread=560 logic_thread=560 candidates=3 attempts=34719 ok=15424 errors=0 empty=19295 samples=154711 unique=3845`。候选：560（main，`managed=0`）、38212（`logic=2, managed=10`）、31440（`managed=10`）。

- **`0xF426FB4` 不是装备入口**：它位于 `GameManager.OnApplicationFocus`（方法入口 `0xF426E80`，偏移 `+0x134`）。反汇编显示它处理焦点参数（`testb %r8b`）、记录时间戳、调用 UI 通知，最后 `callq ...; cmpl $0xB,%eax` 判断屏幕/显示状态。它对应老板从启动器点回游戏时的焦点切换，不是换装。
- **`0xF428110` / `0xF42A626` / `0x117BC74B`**：分别是 `GameManager.Update`（entry `0xF4280E0`）、`LateUpdate`（entry `0xF42A560`）与 `LFEMMJADHPE.Tick` 的帧，来自候选 38212，属于基线循环。
- 其他 NEW 解析为 `BHBBNHFEPPB.Tick`、`CameraStateMgr.Flush/FlushStateData`、`JFFEIBPPPJB.DLDGHBJPKAK`、`NBOJKDMGIEF.EKNALBDDJGM`，仍是相机/UI tick，没有装备写入。
- **主线程选择仍然错误**：TID 560 是最小 TID，但 `managed=0` 且 512 字栈内没有托管帧，说明它是启动器/反作弊/引导线程，不是 Unity 逻辑线程；真正的逻辑线程是 38212（`logic_frames=2`，栈里有 Update/Tick）。
- `OLGAOPDJCBM.HandleInputActionEvent`（`0x127F7E70`）从 201ms 起就在基线栈里，是 UI 输入分发器，可作为向上找页面的根。

下一步建议（仍未调用、未写内存）：

1. 采样器改为优先选 `logic_frames > 0` 的线程（即 38212），主线程只作兜底；间隔降到 0.5ms，并用“与上一帧栈相比新出现的帧”计数，减少长期驻留帧的噪声。
2. 同步构建**全量方法入口表**（遍历所有类的方法入口，只对命中 RVA 解码名称），这样 UI 页面/对话框的方法也能显示为 `类.方法`，而不是 `?`。
3. 若仍抓不到，再评估硬件断点：读取目标 AvatarData 的 `+0x68` 列表内部数组，对花部位元素设只读监视（不改游戏内存，但需要异常处理与安全评估）。

#### 最后一版采样器（2026-12-06 22:13:16）

按“最后一版采样迭代”实现：

- **线程选择**：优先 `logic_frames > 0` 的线程（这次应是 38212），没有则选 `managed_frames > 0`，最后才用最小 TID 兜底；不再强制主线程优先。
- **0.5ms 采样**：`INTERVAL = 500µs`；栈读取改为一次/分块 `read_bytes`（每次最多 512 字节），不再逐字 `read_u64`，避免高频采样开销。
- **新帧差分**：对主候选线程维护上一帧的 RVA 集合，统计“相对上一帧新出现的帧”到 `## NEW FRAMES (DIFF)`，抑制长期驻留的 Update/Tick 帧。
- **输入分发链**：把 `OLGAOPDJCBM.HandleInputActionEvent`（`0x127F7E70`，span `0x2000`）作为关注点；当它出现在主候选栈里时，把同栈其它帧计入 `## HANDLE INPUT CHAIN`。
- **全量方法入口表**：采样后遍历类型定义表/运行时类型表/metaTbl 的所有类，用新增的 `read_method_pointers` 只读方法入口（不解码名称），建立完整 entry RVA 表；报告阶段只对命中的 RVA 懒解码 `类.方法`，因此 UI 页面/对话框方法也能显示名称。
- 输出包含 `## HOT METHODS`、`## NEW FRAMES (DIFF)`、`## HANDLE INPUT CHAIN`、`## NEW DURING WINDOW`；头含 `main_thread`、`logic_thread` 与 attempts/ok/errors/empty/samples。

构建 `GenshinGoAgent.dll` 22:13:16、1,186,304 字节，34 个 agent 测试通过、clippy 干净；已复制到 `target\debug`（游戏关闭时）并校验 SHA256 一致。

这是最后一版采样迭代：若仍抓不到装备写入链，就停止采样线，改评估对目标 `AvatarData + 0x68` 列表数组的硬件监视，或按当前证据收尾。

### 硬件监视 `AvatarData+0x68` 写入点：可行性、风险与最小方案

采样路线已到最后一版仍未捕获 UI 点击链，按约定停手。下面是对“硬件监视装备列表写入点”的评估。

**目标地址**

`AvatarData + 0x68` 指向一个 `List<u64>`；列表的 `_items` 字段偏移由 `list_layout` 从类字段动态解析，数组对象长度在 `+0x18`、元素数据在 `+0x20`。因此花部位元素地址为：

```text
list_obj = *(avatar + 0x68)
items    = *(list_obj + _items_off)
watch    = items + 0x20 + flower_index * 8
```

设置前必须只读校验 `*watch` 等于当前快照里该角色的花部位 GUID，避免看错槽位。

**机制（VEH + DR 寄存器）**

- 进程内安装 `AddVectoredExceptionHandler`。
- 对目标线程 `GetThreadContext` → 设置 `Dr0 = watch`、`Dr7` 的 `L0=1`、`RW0=01`（写）、`LEN0=10`（8 字节）→ `SetThreadContext`。
- 数据断点在写指令**执行后**触发 `STATUS_SINGLE_STEP`（0x80000004）；VEH 从 `ContextRecord->Rip` 记录写入者地址与线程 id 到预分配原子变量，清除 `Dr0/L0`，返回 `EXCEPTION_CONTINUE_EXECUTION`。
- 不改游戏代码、不写游戏内存，只改线程调试寄存器与异常处理。

**风险**

- VEH 运行在游戏线程上，任何分配/加锁/日志/递归异常都可能卡死或崩溃；实现必须只用预分配缓冲与原子变量，异常处理返回后立即恢复。
- 反作弊可能检测调试寄存器或 VEH，存在封号/崩溃风险；这是主要风险。
- DR 断点按线程生效；需要同时覆盖游戏逻辑线程与 UI/点击线程，漏掉线程就漏掉写入。
- 每个线程只有 4 个 DR 槽；只用一个，不能破坏已有槽位。
- 列表数组可能因扩容/切场景重建，监视地址会失效；需要重新读取并重新装。
- 若装备路径替换的是 `avatar+0x68` 的列表指针而不是数组元素，监视元素会漏；可改为监视 `avatar+0x68`（但只能抓到指针替换）。
- 8 字节写监视在 x86_64 上通常可用，但需在目标 CPU/系统上先做无害自测。

**最小方案**

1. 只在老板打开花部位替换界面后执行；读取目标角色的 `+0x68` 列表，解析 `_items`，校验当前花 GUID。
2. 安装 VEH，只对逻辑线程（必要时加 UI 线程）设置一个 8 字节写监视。
3. 老板点一次“装备”；VEH 记录写入者 RIP 后立即清除监视并卸载 VEH。
4. 报告 `YS+0x...`，离线反汇编该 store 及其调用者，定位装备方法。
5. 失败即停：任何非预期异常立即解除监视并继续执行，不重试、不写内存、不碰其它线程。

**是否值得做（判断）**

- 技术上可行，且是采样/静态分析失败后最直接的定位手段；能直接给出“谁写花部位 GUID”。
- 风险中高，主要来自反作弊与 VEH 稳定性；需要一次短窗口、只换花、单次点击、严格失败即停。
- 建议：**只有当老板明确接受反作弊/账号风险时再做**；否则停止在这条线，按现有只读证据收尾，并记录“未在不使用侵入式调试的前提下确认装备写入入口”。若批准，单独构建一个仅用于该实验的 agent，默认关闭，不进入生产路径。

### 硬件监视最小实现（`watch-probe` feature，2026-12-06 22:33:27）

老板批准后，按最小方案实现为**独立的 Cargo feature**（默认关闭，正常构建不包含）：

- `agent/Cargo.toml` 增加 `watch-probe` feature；`live/mod.rs` 只在 `all(windows, feature="watch-probe")` 时编译 `watch` 模块；`wear.rs` 的硬件监视分支同样受 feature 门控。正常构建的行为完全不变。
- 只选**一个游戏逻辑线程**：遍历线程，读 256 个栈字，按 `GameManager.Update`/`LFEMMJADHPE.Tick` 帧数优先、`il2cpp` 帧数次之选一个线程。
- 只设**一个 8 字节写监视**：`Dr0 = items + 0x20 + flower_index*8`（当前花部位在 `List<u64>` 中的元素）；`Dr7` 的 L0=1、RW0=01、LEN0=10；保存该线程原来的 Dr0–Dr3/Dr7。
- 设置前用当前快照的该部位 GUID 在列表中定位下标，只读校验；未命中则下标 0。
- VEH 捕获 `EXCEPTION_SINGLE_STEP`：记录首个命中的 RIP、线程、RSP、命中次数与最多 64 个栈字；**在 ContextRecord 里清除 Dr0 与 L0**，然后 `EXCEPTION_CONTINUE_EXECUTION`，保证只命中一次。
- 监视线程每 20ms 检查是否命中，命中后**立即停止**并恢复 Dr 寄存器，再卸载 VEH；最长 30 秒。若恢复失败，保留 VEH 防止崩溃，并在报告写 `warning`。
- `self_test` 在当前线程往返设置/恢复 Dr0（不启用 L0），证明 `SetThreadContext` 可用。
- 输出 `%TEMP%\genshin_go_watch_probe.txt`：target/watch、self_test、watched_thread、arm、restored、hit_rip=YS+0x..、tid、rsp、命中指令前后 48 字节机器码、命中时栈。

构建方式：`./scripts/build-agent.ps1 -Release -Destination <目录> -Features watch-probe`（脚本已支持 `-Features`）。feature 构建 35 个测试通过，普通构建 34 个测试通过，两者 clippy 均干净。当前 feature 构建 `22:33:27、1,184,256 字节`，待游戏关闭后复制到 `target\debug`。

若 30 秒无命中，说明该路径未写这个元素（可能替换列表指针或走网络确认），按约定停止这条线。

#### 22:29 全线程监视结果分析（hits=0 / self_test=false）

老板实际运行的是 22:29 的全线程构建，报告：

```text
target avatar=0x7002265B000 guid=0xEE56F2E000299F2 list=0x70022664800 items=0x70023DA87E0 index=3
watch_field=0x7002265B068 watch_element=0x70023DA8818
self_test=false
veh_install=ok armed=196 arm_failed=0
window_ms=30000
restored=192 restore_failed=4 hits=0
warning=veh_left_installed
```

- `self_test=false` 是**测试自身的问题**：当时用 `GetCurrentThread()` 伪句柄调用 `SetThreadContext`；伪句柄可用于读取，但写入不可靠。已改为 `OpenThread(THREAD_GET_CONTEXT|THREAD_SET_CONTEXT|...)` 真句柄。`armed=196 arm_failed=0` 说明对其它线程的真句柄 `SetThreadContext` 是成功的。
- `restore_failed=4`：196 个线程中 4 个在 30 秒内退出（线程池常见）；死线程的 Dr 不再生效，但代码无法区分“退出”与“受保护”，因此保留 VEH 是安全选择。最小构建只监视一个线程，恢复失败预期为 0。
- `hits=0` 的可能原因：`index=3` 是按当前花 GUID 找到的位置，但装备可能先 `Remove` 再 `Add`（索引变化）、替换整个 `List` 对象、写的是别的容器，或客户端只是发请求、由服务器回包刷新。全线程构建的断点确实已装（arm 成功），所以不是“没装上”，更可能是写地址/写入方式不同。
- 修正后的 feature 构建 22:35:24、1,184,256 字节：只选一个逻辑线程、只监视花部位元素一个 8 字节写、命中即清 Dr0/L0 并立即恢复/卸载；self_test 改用真句柄。已复制到 `target\debug` 并校验 SHA256 `83232149…4EBED1`。

结论：**可以在不加大风险的前提下补一次最小实验**——范围从 196 线程/2 个断点降到 1 线程/1 个断点，命中即停。若这次 `self_test=ok`、`arm=ok` 仍 `hits=0`，就停止这条线，不再重启。若老板不愿再开窗口，则按现有证据收尾。

## 三条路线的最终结论（2026-12-06 收尾）

### 1. 外部扫描（#125 路线）

- 做到：用外部 `OpenProcess(PROCESS_VM_READ|PROCESS_QUERY_INFORMATION)` 验证了类型定义表 `0x5BC8F18`、运行时类型表 `0x5BC8AD8`、`metaTbl 0x5BC8F10`、`method_info+0x30 -> method_def` 与名称反解；生成了 25,924 个方法的映射（`%TEMP%\genshin_go_wear_method_map.txt`），并按类/方法名找过候选。
- 卡在：medium 完整性下对高完整性 `YuanShen.exe` 读取返回 `os error 5`；外部扫描里 `AvatarData`/`ReliquaryItem` 的 methods 为 0；所有托管装备方法名混淆，名称匹配只找到 `Miscs.GetAvatarEquipPattern`/`SelectEquipTargets` 两个只读辅助；参数布局无法从外部可靠确认。
- 证据：`docs/validation/issue-125.md`、方法映射文件、`OpenProcess` 失败记录。

### 2. 协议层（#126 路线）

- 做到：确认了参考语义与协议方向（`PUT /avatar/{guid}/equip`、双 GUID），明确了客户端最终会走请求/回包刷新。
- 卡在：不能伪造服务器请求、不能修改账号/数据；没有可验证的测试服务器；客户端网络发送入口未确认；在只读与不伪造请求的边界内无法闭环。
- 证据：issue #126 与协议文档。

### 3. 进程内采样与硬件监视（#127 主线）

- 进程内元数据自解析：合并类型定义表/运行时类型表/metaTbl，扫描 123,097 个类，产出 65 个装备类候选与 entry RVA；活对象 `klass` 路径确认 `AvatarData`/`ReliquaryItem` methods=0（纯数据类），`HDAGEENEGPJ` 是 ItemModule；65 个候选反汇编后没有 `(u64,u64)->bool`，`BJFFLFDFGGC` 是排序比较器。
- 调用采样：多轮 30 秒窗口（最高 456,484 样本）只看到 `GameManager.Update/LateUpdate`、`LFEMMJADHPE.Tick`、相机、线程池/网络等待帧；`0xF426FB4` 是 `GameManager.OnApplicationFocus`；`0x19C0A31B` 是 TimeSpan/计时器；`OLGAOPDJCBM.HandleInputActionEvent` 链未出现装备帧。
- 硬件监视：VEH + DR0/DR1 的 22:29 全线程版本得到 `self_test=false`（`GetCurrentThread()` 伪句柄调用 `SetThreadContext` 的测试缺陷，已改真句柄）、`armed=196`、`restore_failed=4`（线程池线程退出）、`hits=0`；随后按约定停止，未再追加最小实验。
- 卡在：装备写入点没有被任何只读手段捕获；可能是先 `Remove` 再 `Add` 导致索引变化、替换整个列表对象、写不同容器、或客户端只发请求由服务器回包刷新。安全边界内无法继续确认。

### 结论与建议

- **只读枚举可用**：进程内元数据/活对象/方法表/仓库与快照读取已经能稳定工作，足以支撑角色、圣遗物、装备状态的只读展示与校验。
- **写入入口在安全边界内无法确认**：在不伪造请求、不写内存、不做未授权侵入式调试、且无法使用测试账号/反作弊豁免的前提下，无法把“真实游戏内穿戴”钉到唯一入口。
- **建议把游戏内真实穿戴移出本期范围**：保持 `VERIFIED_WEAR_ENTRIES` 为空、代理对穿戴请求继续 fail-closed（只读探针/诊断）；#127 保持打开，不勾选实机穿戴验收项；自动换装继续走只读/预设展示或后续重新立项。
- 本轮不合并新代码、不关闭 issue；分支 `IannTao/127` 保留全部实验提交，供后续有测试环境时复用。

### 未来若要做，需要的前提

- 专用测试账号与测试服务器（允许发送真实装备请求并验证回包）。
- 反作弊/安全团队书面豁免或白名单，明确允许调试寄存器、VEH、调试器附加。
- 专用客户端构建：保留 IL2CPP 导出/符号或提供官方调试接口，避免依赖混淆偏移。
- 受控的测试环境与可回滚的账号数据；明确的法律/ToS 评审与负责人签核。
- 更合适的观测手段：官方/授权服务器 API，或在允许调试的构建上用 trace/hook 取代盲采样与硬件断点。

### 最小实验构建交接（feature `watch-probe`，22:35:24）

给 #128/agy 复用的最后一次实验构建：

- 构建命令：`./scripts/build-agent.ps1 -Release -Destination <启动器目录> -Features watch-probe`（`scripts/build-agent.ps1` 已支持 `-Features`）。
- 产物：`target\release\GenshinGoAgent\GenshinGoAgent.dll`，22:35:24、1,184,256 字节，SHA256 `832321494AB5F29B6795DFFAEDCFA5A86F0C5B4F6C543037C8BEC098F74EBED1`；已复制到 `target\debug\GenshinGoAgent\GenshinGoAgent.dll` 并校验一致。
- 相对 22:29 全线程版的改动：`watch-probe` feature 默认关闭；只选一个逻辑线程；只设一个 8 字节写监视（当前花部位元素 `items+0x20+index*8`）；`self_test` 改用 `OpenThread` 真句柄；命中时在 ContextRecord 里清除 Dr0/L0，记录后立即恢复 Dr 并卸载 VEH；最长 30 秒；恢复失败时保留 VEH 防止单步崩溃。
- 源码位置（分支 `IannTao/127`，未合并）：`agent/src/live/watch.rs`、`agent/src/live/mod.rs`、`agent/src/live/wear.rs`、`agent/Cargo.toml`、`scripts/build-agent.ps1`；提交 `f26654e`、`a76a163`。
- 操作步骤：启动游戏并注入 → 打开圣遗物替换界面（花部位）→ 点调试按钮（开启 30 秒监视）→ 点一次“装备” → 等 `%TEMP%\genshin_go_watch_probe.txt`。
- 报告字段：`target`、`watch_element`、`self_test`、`watched_thread`、`veh_install/arm`、`restored/hits`、`hit_rip=YS+0x..`、`tid`、`rsp`、`hit_code`（命中指令前后 48 字节）、`hit_stack`。
- 已知风险：调试寄存器/VEH 可能被反作弊检测；恢复失败会保留 VEH，此时必须关闭游戏；`hits=0` 可能是列表替换、Remove/Add 索引变化、不同容器或服务器回包刷新；`self_test` 必须为 `ok` 才说明 `SetThreadContext` 在本机可靠。
- #127 已关闭；该分支与构建仅作为 #128 的离线研究/复现素材，不合并到 main。

## 本轮验证

- `cargo test --locked -p genshin-go-agent --lib`：35 passed / 0 failed / 2 ignored（ignored 为需要管理员与运行中游戏的只读测试）。
- `cargo clippy --locked -p genshin-go-agent --all-targets -- -D warnings`：通过。
- 全量 `./scripts/check-windows.ps1`：通过（退出码 0）。`cargo fmt --check`、零宽字符与文档链接检查、`cargo clippy --locked --workspace --all-targets -- -D warnings`、`cargo test --locked --lib`、游戏资料包/Issue 同步/子任务发布脚本离线测试、`nsh check`、NSH 根项目 `nsh test`、NSH 隔离夹具 `nsh check` 与 `nsh test`（71 tests，71 passed，0 failed）均通过。

## 只读与范围声明

- 未调用 `WriteProcessMemory`、未创建远程线程、未注入 DLL、未在运行中的游戏里执行探针或换装调用、未修改游戏文件或账号状态；探针代码只调用只读的 IL2CPP 元数据接口与 Unity `FindObjectsOfType` 查询。
- 未联网、未伪造服务器请求、未调用或打包第三方 `ApiServer.dll`；参考工具仅用于静态字符串/RTTI 对照。
- 未勾选 #127 的真实换装验收项；#127 保持打开，#85/#86 的实机穿戴项继续按原约定处理。
