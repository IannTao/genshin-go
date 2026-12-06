# #127 注入 DLL 内调用游戏换装函数（进程内实现）验证记录

验证日期：2026-12-06。验证对象：国服官服原神 `7.2.0` 客户端（`YuanShen.exe`，PE `TimeDateStamp=0x6AD886FB`）与第一方游戏内代理 `genshin-go-agent`。本轮完成**进程内只读探针与调用框架**，但未获得可调用的换装入口，未执行任何真实换装；#127 保持打开。

> 安全声明：本轮只读取本机已安装的游戏文件、`%TEMP%` 下既有的只读扫描产物与 ETW 跟踪，以及本地参考工具 `ApiServer.dll` 的静态字符串/RTTI。没有注入、没有调用游戏方法、没有 `WriteProcessMemory`、没有联网、没有修改账号数据，也没有把第三方二进制打包进仓库。真实调用仍需老板明确同意的真机窗口。

## 结论摘要

- **GameAssembly 导出 IL2CPP API 的假设不成立**：7.2.0 没有独立的 `GameAssembly.dll`；`YuanShen.exe` 是约 450 MB 的单体镜像，IL2CPP 代码在名为 `il2cpp` 的 PE 段（`VirtualSize=0x136A2AD0`，约 325 MB）。`YuanShen.exe` 的 PE 导出表只有 `AmdPowerXpressRequestHighPerformance`、`D3D12SDKPath`、`D3D12SDKVersion`、`NvOptimusEnablement` 四个符号，没有 `il2cpp_*`；`mhypbase.dll` 与 `rtlbase.dll` 也没有 `il2cpp_*` 导出。
- **参考工具确实在进程内使用完整 IL2CPP API**：本地 `ApiServer.dll` 解包后包含 `il2cpp_domain_get`、`il2cpp_class_from_name`、`il2cpp_class_get_methods`、`il2cpp_resolve_icall`、`il2cpp_runtime_invoke`、`il2cpp_thread_attach` 等名称表，并有 `Avatar::SetRelic(unsigned __int64, unsigned __int64) -> bool` 的 RTTI。它通过 `SetWindowsHookEx` 注入游戏线程，内部用 oatpp 提供 `http://localhost:27115`，换装接口为 `PUT /avatar/{guid}/equip`，请求体 `{"relicGuid": ...}`。这支持“两个 GUID 的进程内调用”方向，但不能作为第一方入口地址证据；二进制未随仓库分发。
- **代理侧已实现进程内探针**：首次真实穿戴时，代理会在当前进程内向 Windows 加载器查询 `il2cpp_*` 导出；若可用，用运行时 API 枚举 `HDAGEENEGPJ`、`CJJDJJNDMEP`、`LOPOKBINJOP`、`MonoRelicSelectEquipDialog`、`NetworkManager` 等类的全部方法签名，并标记 `(System.UInt64, System.UInt64)` 候选；若不可用，回退到现有运行时元数据表扫描。结果写入 `%TEMP%\genshin_go_wear_probe.txt`，不调用任何游戏方法。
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

## 代理实现

### 新增 `agent/src/live/il2cpp_api.rs`

- `Il2CppApi::load()`：对当前主模块与 `GameAssembly.dll` 调用 `GetModuleHandleW` + `GetProcAddress`，收集 `il2cpp_*` 地址与缺失项。
- `is_complete()` / `address()`：判断枚举所需的最小 API 集合。
- `open_image(&["Assembly-CSharp.dll", "GenshinImpact.dll"])`：打开托管程序集并取 image。
- `find_class` / `find_method`：按类名/方法名解析 `MethodInfo*`。
- `describe_class`：通过 `il2cpp_class_get_methods`、`il2cpp_method_get_name`、`il2cpp_method_get_param_count`、`il2cpp_method_get_param`、`il2cpp_method_get_return_type`、`il2cpp_type_get_name` 输出方法名、参数类型与返回类型。
- `attach_thread` / `detach_thread` / `invoke`：为已验证入口准备线程附加、参数数组与托管异常检查。
- 单元测试：识别 `(System.UInt64, System.UInt64)` 的 GUID 对签名。

### 修改 `agent/src/live/wear.rs`

- 首次真实穿戴不再只写旧的候选方法表，而是运行进程内探针，输出到 `%TEMP%\genshin_go_wear_probe.txt`：
  - `## IL2CPP API`：每个导出是否解析、地址、缺失项；
  - `## BUILD`：主模块基址、PE、钉死 PE；
  - `## CLASS METHODS`：探针类的全部方法签名，`(System.UInt64, System.UInt64)` 标记为 `[GUID-PAIR]`；
  - `## METADATA TABLE CANDIDATES`：API 不可用时的运行时方法表回退结果。
- `VERIFIED_WEAR_ENTRIES` 是唯一的调用白名单，当前为空。没有实机证据就不构造 `VerifiedWearEntry`，因此不会调用游戏方法。
- 已实现通用 `execute_wear`：调用前读取当前部位（GUID/指纹），调用后重新读取并同时比对目标实例 GUID 与启动器下发的期望指纹；不一致时若原部位有实例则调用原实例回滚，原部位为空则明确报告“未自动清空”，不伪造成功。`GameSource::equip` 与 `live::equip` 已增加 `expected_fingerprint` 参数，由 #85 的逐部位命令透传。
- 离线测试覆盖：GUID 对签名识别、部位状态读取、GUID 与指纹均匹配的成功路径、调用后不一致回滚、空位无法回滚、探针在非游戏进程中的只读输出。

### 未接入的部分

`VerifiedWearEntry` 的字段（类名、方法名、参数数量、静态/单例接收者、程序集）已经能被 `invoke` 使用，但当前构建没有填入任何条目。填入条件见下节。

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

因此本轮只完成“只读定位 + 调用框架”，没有对任何角色/实例执行写入，也没有生成装备备份或改动账号数据。

## 解除卡点的下一步（需要老板真机窗口）

1. 构建并注入代理：`./scripts/build-agent.ps1 -Release -Destination <启动器目录>`，由启动器以管理员权限启动游戏并加载 `GenshinGoAgent/GenshinGoAgent.dll`。
2. 在游戏内触发一次穿戴（或调用代理的 `wear` 请求），读取 `%TEMP%\genshin_go_wear_probe.txt`：
   - 若 `## IL2CPP API` 显示 `complete=true`，从 `## CLASS METHODS` 找 `[GUID-PAIR]` 方法；
   - 若仍缺失，记录缺失项，改用受保护 `GetProcAddress`/特征码方案，并保留反汇编证据。
3. 对候选方法做反汇编/调用约定确认：参数是否为两个 `u64`、是否为实例方法、接收者来自哪个单例、是否要求游戏主线程；不确定就不写。
4. 把确认的类名、方法名、参数数量、接收者写入 `VERIFIED_WEAR_ENTRIES`，只对当前角色换一个“花”部位；调用前记录角色/原实例/目标实例 GUID 与指纹，调用后立即只读复核，失败回滚或明确失败。
5. 实机通过后再更新 #85/#86 的穿戴实机项并接入自动换装触发路径；在此之前 #127 保持打开。

## 本轮验证

- `cargo test --locked -p genshin-go-agent --lib`：30 passed / 0 failed / 2 ignored（ignored 为需要管理员与运行中游戏的只读测试）。
- `cargo clippy --locked -p genshin-go-agent --all-targets -- -D warnings`：通过。
- 全量 `./scripts/check-windows.ps1`：通过（退出码 0）。`cargo fmt --check`、零宽字符与文档链接检查、`cargo clippy --locked --workspace --all-targets -- -D warnings`、`cargo test --locked --lib`、游戏资料包/Issue 同步/子任务发布脚本离线测试、`nsh check`、NSH 根项目 `nsh test`、NSH 隔离夹具 `nsh check` 与 `nsh test`（71 tests，71 passed，0 failed）均通过。

## 只读与范围声明

- 未调用 `WriteProcessMemory`、未创建远程线程、未注入 DLL、未调用任何游戏内部方法、未修改游戏文件或账号状态。
- 未联网、未伪造服务器请求、未调用或打包第三方 `ApiServer.dll`；参考工具仅用于静态字符串/RTTI 对照。
- 未勾选 #127 的真实换装验收项；#127 保持打开，#85/#86 的实机穿戴项继续按原约定处理。
