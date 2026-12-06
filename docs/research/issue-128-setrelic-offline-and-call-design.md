# #128 参考实现换装调用链的离线结论与进程内最小调用设计

调研日期：2026-12-06。对象：国服官服原神 `7.2.0` 客户端（`YuanShen.exe`，PE `TimeDateStamp=0x6AD886FB`）、第一方代理 `agent/src/live`，以及本地参考工具 `C:\Users\tyc\Downloads\Compressed\win-x64`（`RelicService.exe` 与 `ApiServer.dll`）。

> 安全声明：本轮只做离线静态分析（读本机文件、反汇编磁盘上的 `YuanShen.exe`、读取 `%TEMP%` 下既有的只读扫描产物与 ETW 结果），并在离线方法表上做统计。没有启动或注入游戏、没有附加进程、没有 `WriteProcessMemory`、没有发网络请求、没有修改账号数据、没有把第三方二进制加入构建或提交到仓库。参考工具只作为方法参考。

## 结论摘要

1. **参考实现的 `Avatar::SetRelic` 不是游戏函数，而是第三方自建的 C++ 门面（facade）**。`ApiServer.dll` 的 RTTI 里同时存在自建结构 `.?AUAvatarData@@`、`.?AUIl2CppExceptionWrapper@@`，以及指向成员函数 `bool (Avatar::*)(u64,u64)` 的 `std::_Binder`。这说明第三方在 C++ 侧重新声明了游戏的数据布局，用 `il2cpp_*` 名称表在运行时解析托管类/方法，再由自己的 `Avatar::SetRelic` 门面去调用。因此 #125/#127 把 `(u64,u64)->bool` 当作「游戏方法签名证据」是不严谨的：它首先是门面签名，只能作为「双 GUID 语义」的旁证。
2. **参考实现的调用点无法用静态反汇编还原**。`ApiServer.dll` 是加壳的：`.text`/`.rdata`/`.Goe` 在文件里的 `RawDataSize` 都是 0，真实代码与字符串在运行期解压/解密，21.5 MB 的载荷放在可执行的 `.-.K` 段；内存 dump 里能定位到 `equipRelic` 端点注册代码（位于 `.Goe`），但指令流被混淆填充，线性反汇编会把填充当成指令；解析类名/方法名的字符串在运行期解密。可静态确认的只有 HTTP 契约、DTO、门面方法集合与 `il2cpp_*` 名称表。
3. **能够确认的调用形态**：`PUT /avatar/{guid}/equip`，body `{"relicGuid": …}`；门面提供 `SetRelic(u64,u64)->bool`、`GetAvatarData(u64)`、`GetRelics(u64)`、`HasRelic(u64)`、`OnNotify(const MoleMole::Notify*)`、一个无参方法；返回值经 `oatpp::any` 包装。参数顺序按同门面单 GUID 方法与客户端 C# 调用顺序推断为 **(角色 GUID, 圣遗物实例 GUID)**，置信度高但未获静态证明。
4. **7.2 侧「按签名筛 (u64,u64)->bool」已经到极限**。用全量方法表（25,924 条，11,835 个不同入口）叠加磁盘 `YuanShen.exe` 的逐方法反汇编（1,289 万条指令）得到：双参数样貌 2,601 个，其中带布尔返回样式 250 个、混淆游戏类 175 个；**没有一个是可语义锚定的换装写入方法**。ItemModule（`HDAGEENEGPJ`）64 个方法在全库只有 16 个直接调用者，其中 12 个在 ItemModule 内部，外部只有 4 个，且这 175 个候选里没有任何一个直接调用 ItemModule。跨模块调用大量走虚方法/委托，直接调用图里看不到装备链。
5. **最小调用设计**已给出：入口钉死为「类名 + 方法名 + 入口 RVA + 参数形态 + 线程契约」的白名单；7.2 没有 `il2cpp_*` 导出，必须按原生 ABI 直接调方法指针，不能用 `il2cpp_runtime_invoke`；调用放在游戏主线程（建议用窗口消息把命令投递到 UI 线程，参考实现也用 `SetWindowsHookEx` 证明这条通路可用）；调用前后用现有只读快照校验并在失败时换回原装备。
6. **真机仍需要老板批准并留窗口**。静态分析已无法再缩小到唯一入口，下一步必须先做一次「写点捕获」把入口钉死，再才可能做单件换装实验。本轮不调用、不写内存、不联网。

## 1. 参考实现的组成与契约

### 1.1 组成

| 文件 | 大小 | 性质 | 作用 |
|---|---:|---|---|
| `RelicService.exe` | 8,850,217 | .NET（可完整反编译） | GUI 与业务层，只通过 HTTP 调用本机服务 |
| `ApiServer.dll` | 21,505,408 | 原生 x64，加壳 | 注入游戏，提供 `http://localhost:27115` API，真正调用游戏 |
| `e_sqlite3.dll` | 1,691,648 | 原生 | SQLite |
| `RelicService.db` | 86,016 | SQLite | 本地数据 |

`ApiServer.dll` 的导出只有两个：`WndProc`（RVA `0x2F310`）与 `GetWndProc`（RVA `0x2F330`）。`RelicService.exe` 的注入方式是 `LoadLibrary` + `GetProcAddress("WndProc")` + `SetWindowsHookEx(WH_CALLWNDPROC, …)` + `PostThreadMessage`，注入目标是窗口类名为 `UnityWndClass` 的 `yuanshen.exe`/`genshinimpact.exe`。

### 1.2 HTTP 契约（来自反编译的 C# 客户端）

```text
GET  /user/uid
GET  /scene/id
GET  /team-manager/avatars/all
GET  /team-manager/team/current
GET  /avatar/{guid}
GET  /avatar/{guid}/relic/current
PUT  /avatar/{guid}/equip            body: {"relicGuid": <ulong>}
GET  /textmap/{id}
GET  /sprite/image/{name}
POST /ui/crafting
```

自动换装的两个入口（`AutoEquipService.OnTeamChanged` / `OnSceneChanged`）逐件调用：

```csharp
foreach (DbRelicItem relicItem in profile.RelicItems)
    await _equipService.WearEquip(avatarGuid, relicItem.Guid);
```

`WearEquip` 的实现是：

```csharp
await _network.UpdateAvatarEquipAsync(avatarGuid, relicGuid); // PUT
return true;                                                   // 失败只抛异常
```

也就是说，**参考实现只关心 HTTP 是否 2xx，不解析 `SetRelic` 的返回值，也没有失败重试或回滚**；成功与否靠界面上手动刷新角色圣遗物来确认。这一点对我们的设计是反面教材：必须自己校验快照。

`ApiServer.dll` 里的同名端点与 DTO 字符串（`0x5F4B78` 起）与 C# 侧一一对应：`getUserUid`、`getSceneId`、`showMessage`、`getAllAvatar`、`getCurrentTeam`、`EquipRelicDto`、`relicGuid`、`getAvatarData`、`getAvatarRelic`、`getRelicExists`、`equipRelic`、`equipRelicDto`，以及错误串 `Missing PATH parameter 'guid'`、`Invalid PATH parameter 'guid'. Expected type is 'UInt64'`、`Missing valid body parameter 'equipRelicDto'`。

### 1.3 RTTI 揭示的调用形态

`ApiServer.dll` 的 RTTI 里有一组 `std::_Binder` 与 `std::_Func_impl_no_alloc`，全部以 `oatpp::any` 为返回类型，绑定的成员函数为：

| 绑定 | 成员函数 | 参数 | 含义 |
|---|---|---|---|
| `0x629910` | `bool (Avatar::*)(u64, u64)` | 双 GUID | `SetRelic` |
| `0x629970` | `AvatarData (Avatar::*)(u64)` | 角色 GUID | `GetAvatarData` |
| `0x629A80` | `std::vector<RelicData> (Avatar::*)(u64)` | 角色 GUID | `GetRelics` |
| `0x629B10` | `bool (Avatar::*)(u64)` | 单个 GUID | `HasRelic` |
| `0x629820` | `void (Avatar::*)(const MoleMole::Notify*)` | 通知对象 | `OnNotify` |
| `0x629890` | `void (Avatar::*)()` | 无 | 其它刷新 |

关键推断与依据：

- **这是门面，不是游戏函数**。托管方法（IL2CPP）只能以裸函数指针调用，不存在 C++ 成员函数指针；而这里能形成 `P8Avatar@@EAA_N_K0@Z` 的成员函数指针，说明 `Avatar` 是第三方自己编译的 C++ 类。同时二进制里有 `.?AUAvatarData@@`（自建结构体）与 `.?AUIl2CppExceptionWrapper@@`，即第三方在 C++ 侧重声明了游戏数据布局，再通过 IL2CPP 运行时调用托管方法。
- **门面内部使用完整 IL2CPP API**。字符串表里有 `il2cpp_domain_get`、`il2cpp_class_from_name`、`il2cpp_class_get_methods`、`il2cpp_class_get_method_from_name`、`il2cpp_method_get_param_count`、`il2cpp_field_get_offset`、`il2cpp_object_new`、`il2cpp_string_new`、`il2cpp_resolve_icall`、`il2cpp_runtime_invoke`、`il2cpp_gc_disable`、`il2cpp_thread_attach`、`il2cpp_thread_detach`。这说明它按「类名 + 方法名 + 参数个数」解析托管方法（`il2cpp_class_get_method_from_name` 需要名字；7.2 的名字是 11 位混淆名，因此第三方必然自带一份按版本加密的映射）。
- **参数顺序的推断**：同门面的其余方法都以「角色 GUID」为唯一 `u64` 参数（`GetAvatarData`/`GetRelics`/`HasRelic`），HTTP 路径是 `/avatar/{guid}/equip`，C# 调用顺序是 `(avatarGuid, relicGuid)`，因此 `SetRelic` 的参数顺序几乎可以确定是 **(avatarGuid, relicGuid)**。置信度高，但在真机前必须用「只对一个角色换一件、前后快照比对」来验证；如果顺序反了，最坏情况是把「角色 GUID 当实例 GUID」，服务端会以实例不存在拒绝（retcode 非 0），不会静默改数据，但仍是不可接受的未验证状态。
- **返回布尔但被丢弃**：门面返回 `bool`，`RelicService` 不看结果；因此「客户端本地调用成功」和「服务端确认」是两件事，必须分别验证。

### 1.4 线程证据

- API 服务是 oatpp（字符串表里有 `oatpp::async`、`AbstractCoroutineWithResult`、`HttpRouter` 等），HTTP 请求由服务自己的工作线程处理，不可能跑在会被阻塞的 Unity UI 线程上。
- 同时存在 `il2cpp_thread_attach` / `il2cpp_thread_detach`，说明它会在非 Unity 线程上先 attach 再调用托管方法。
- 结论（置信度中高，非静态证明）：**参考实现是在 HTTP 工作线程上 attach 后直接调用的**，不是通过主线程调度。这证明「非主线程 attach 后调用」在这款游戏上至少被第三方认为可行，但不证明它安全（没有锁/GC 证据）。我们的第一版仍应优先放在主线程。

### 1.5 为什么拿不到「真实调用点」

| 检查 | 结果 |
|---|---|
| `--coff-exports ApiServer.dll` | 只有 `WndProc`、`GetWndProc` |
| 节表 | `.text`(0x1000)/`.rdata`(0x270000)/`.data`/`.pdata`/`.Goe`(0x649000, 可执行) 的 `RawDataSize` 均为 0；`.Yc`、`.rsrc`、`.reloc` 各 512 字节；`.-.K`(0x1193000) `RawDataSize=21,495,296`（压缩载荷） |
| 内存 dump（`%TEMP%\gg_apiserver_unpacked_fixed.bin`，39,931,904 字节） | 能按 RIP 相对寻址找到 `equipRelic`/`equipRelicDto` 的端点注册代码（如 `0xF05474`、`0x111D783`、`0x111DA79`、`0x112E08B`，均落在 `.Goe`） |
| 同段反汇编 | 真实指令之间夹着混淆填充（例：`xorw %r15w,%r10w`、`btsl %r11d,%esi`），线性扫描无法得到可信控制流；真实流程需要从入口做控制流跟踪，本轮未做 |
| 类名/方法名字符串 | 字符串表里没有明文 `Avatar`、`Assembly-CSharp`、`SetRelic`；只有 `il2cpp_*` API 名与 DTO 名，说明名字在运行期解密（dump 里能看到一段逐字符 XOR 的解密循环） |

因此，**「`Avatar::SetRelic` 在 ApiServer 内的真实调用点、参数如何排列、是否加锁」无法从静态材料得到**。可以确定的是它是一条「双 GUID → 门面 → IL2CPP 调用」的链路，并且第三方为此专门做了按版本的名字映射与数据布局重声明。

## 2. 与 7.2.0 IL2CPP 结构的对齐

### 2.1 已稳定的结构（#84 / #125 / #127）

| 结构 | 值 |
|---|---|
| 类型定义表 | `*(YuanShen + 0x5BC8F18)`，89,746 槽 |
| 运行时类型信息表 | `tbl1=*(YS+0x5BC8AD8)`，`arr=*(tbl1+8)`，`arr+index*0x20+0x18` |
| 完整 metaTbl | `*(YS+0x5BC8F10)` |
| `Il2CppClass` | name `+0x70`、methods `+0x98`、count `+0xC2`、fields `+0x60` |
| `MethodInfo` | pointer `+0x08`、method_def `+0x30`；名称在 `method_def+0x08`，用 `+0xBAC097F389642A26` 反解 |
| 单例管理器 | `*(YS+0x586B600)+0x8D30`，字典 `+0x10` |
| 模块 | ItemModule=`HDAGEENEGPJ`、EntityModule=`PIDAHDPFKBG`、PlayerModule=`HBIJFOJIFAH`、TeamModule=`NGCHJLOGLKJ` |
| AvatarData | `LOPOKBINJOP`，74 字段，`+0x68` 为装备 GUID 列表 |
| ReliquaryItem | `CJJDJJNDMEP`，5 字段 |
| `il2cpp_*` 导出 | **不存在**（36 项全部缺失） |

`LOPOKBINJOP` 与 `CJJDJJNDMEP` 的 `klass` 方法表为 0（纯数据类），`HDAGEENEGPJ` 有 64 个方法，`HBIJFOJIFAH` 只有 1 个方法。

### 2.2 方法体全量扫描（本轮新增）

数据来源：`%TEMP%\genshin_go_wear_method_map.txt`（25,924 行，来自运行中进程的方法表快照，其中 11,835 个不同非零入口；**其余 13,870 行 `entry=0`，是当时尚未编译的方法**）+ 磁盘上的 `YuanShen.exe`。

方法：按 RVA 用 `llvm-objdump` 分窗反汇编 `il2cpp` 段（镜像基址 `0x140000000`），按「方法入口 → 下一个入口（最多 0x8000 字节）」归属指令，逐方法统计：

- `reads_r8` 且 `first_write_r8==0`：`%r8` 在第一次被写之前已被读取（实例方法的第 3 个参数位于 `r8`）；
- `disp68_*`：出现 `0x68(reg)` 形式的内存操作（区分读/写）；
- `direct_calls`：直接 `callq` 目标是否落在 ItemModule 方法区间 `0x10803000..0x1080A300`；
- `bool_ret`：出现 `setcc`（布尔返回样式）。

结果：

```text
已编译方法行           12,054
扫描指令总数           12,889,397
r8 先读后写（>20 条）   2,601
再加布尔返回样式          250
再加混淆类名（11 位大写）  175
其中直接调用 ItemModule    0
```

ItemModule 直接调用者（对 `0x10803000..0x1080A300` 的 `callq` 汇总）共 16 个：

```text
HDAEOBDKKOF.MAMFLBMBFCG        7762 条指令，2 次
HDAGEENEGPJ.FDKMFEDOAFD /
  PAIKNHPMOAK / MFLMDIDLCMC /
  BGABMCLFGBE / EEHDGNPACBK /
  EIEJKBKANHH / OGNLEIABCCF /
  DMGLKGKGJLA / OKCLLMEECOJ /
  KPIHCEFNIFJ / OBHMOONKPEN /
  HHOPONEPNIF                  均在 ItemModule 内部
KKLMBGOADJM.DAAJJCLHMAL        105 条指令，2 次
IOHHDBCNLPJ.AODPFJGAEBE        143 条指令，1 次
Miscs.CheckAvatarCanUpgrade    330 条指令，1 次
```

4 个外部调用者里没有一个具备「两个 u64 + 布尔返回」形态；`Miscs.CheckAvatarCanUpgrade` 从名字和调用目标看是升级校验，不是换装。

### 2.3 为什么签名筛选不可靠

1. **签名假设本身来自门面**：`(u64,u64)->bool` 是第三方的 C++ 门面方法，不是被调用的托管方法。第三方用 `il2cpp_runtime_invoke` 时可以自由选择参数形态；托管侧可能是 `(u64,u64)`、`(u64, int)`、`(object, u64)`，也可能是静态方法（此时第一个 u64 在 `rcx` 而不是 `r8`）。
2. **`r8` 判定有噪声**：`r8` 是调用者保存寄存器，很多方法在序言之后才把它当临时寄存器；我们的「读后写」过滤只能说明「入口处 r8 有值」，不能说明它是参数。
3. **跨模块调用是间接的**：ItemModule 的方法大多通过 `callq *offset(%rax)`（接口/虚方法表）调用，直接调用图里看不到；因此「有没有调用 ItemModule」这个判据只能覆盖直接调用。
4. **方法表快照不完整**：13,870 个方法当时 `entry=0`（未编译），真正的装备方法可能就在其中。

### 2.4 通知分发器

`HBIJFOJIFAH.HGAPJLHBOGA`（RVA `0x107CC240`，7,202 条指令）读 `notify+0x22` 的 `u16`，做**二叉搜索**分派到 202 个处理函数（例：`0x165D→0x1507D4530`、`0x13BE→0x1507CD700`、`0x1500→0x1507CD71A`）。这是「服务器通知 → 模块处理」的总入口，但 `0x22` 是内部通知类型而不是协议 CmdId；在缺少 7.2 通知类型表的情况下，无法用它定位 `AvatarEquipChangeNotify`。**保留为下一步的候选锚点**：如果能拿到一次真实换装的通知对象指针，就可以在该分派器上直接读出类型值，再沿对应分支找到「服务器确认后写 AvatarData」的提交函数。

## 3. 在已注入 agent 内调用该函数的最小设计

### 3.1 总体形状

沿用 #127 分支已有的分层（`agent/src/live/wear.rs` 的 `execute_wear` + 回滚），把「已确认入口」从「需要 `Il2CppApi` 完整」改成「按原生 ABI 直接调方法指针」：

```text
read_slot_state(character, slot)        // 现有只读快照，得到原实例 GUID + 指纹
  → 校验目标实例存在、部位匹配、指纹匹配
  → call_entry(receiver, character_guid, artifact_guid)   // 唯一写操作
  → 重新 read_slot_state
  → 匹配目标 GUID 且指纹一致 → 成功
  → 否则若原实例存在 → 用原实例 GUID 再调一次（回滚）
  → 回滚也失败 → 明确报错，不伪造成功
```

`execute_wear` 的「调用前快照 / 调用后复核 / 失败换回原装备 / 空位无法回滚时明确报告」已在 #127 分支实现并有离线测试覆盖，本轮不重复实现。

### 3.2 入口获取（三选一，必须在本构建上钉死）

| 方案 | 做法 | 状态 |
|---|---|---|
| A. 静态钉死 | 在方法表里按「类名 + 方法名 + 参数形态」找唯一候选，写进白名单 | 本轮证明不可行（2,601/250/175，无唯一） |
| B. 写点反查（推荐） | 用 #127 的 `watch-probe` 对 `AvatarData+0x68` 列表元素/列表指针设一次写监视，拿到 `hit_rip`；再在离线边表里反查「谁直接调用这个写点」，得到候选入口 | 需要一次短窗口；`watch-probe` 构建已就绪（`83232149…4EBED1`） |
| C. 通知反查 | 拿到一次真实换装的 `AvatarEquipChangeNotify`，在 `PlayerModule` 分派器里读出类型值，沿分支找到写 AvatarData 的提交函数；再用 B 的边表找它的调用者 | 需要一次手动换装 + 运行时读一次通知对象 |

B 的关键理由：**它不依赖方法签名猜测**。写点是谁写的，由 CPU 直接给出；之后「谁调用写点」可以完全离线（本轮已有 329,755 条直接调用边的工具链）。

### 3.3 调用 ABI

7.2 没有 `il2cpp_*` 导出，`il2cpp_runtime_invoke` 不可用，只能直接调用 `MethodInfo+0x08` 的方法指针：

```rust
type InstanceBoolU64U64 = unsafe extern "system" fn(*mut c_void, u64, u64) -> bool;

let entry = method_pointer(class, method_name); // MethodInfo+0x08
let f: InstanceBoolU64U64 = std::mem::transmute(entry);
let ok = unsafe { f(receiver, avatar_guid, relic_guid) };
```

- 实例方法：`rcx = this`（单例对象或活实例），`rdx = 角色 GUID`，`r8 = 圣遗物实例 GUID`，`al = 返回值`。
- 静态方法：去掉 `this`，参数变为 `rcx/rdx`；白名单里必须显式记录 `static: bool`，不能靠猜。
- 返回结构体（如 `GetAvatarData`）的方法在 SysV/MS ABI 下会有隐藏的 sret 指针，不能套用上面的签名——这也是白名单必须逐条确认的原因。

### 3.4 线程

| 方案 | 说明 | 取舍 |
|---|---|---|
| 主线程 + 窗口消息（推荐 v1） | 用 `SetWindowsHookEx(WH_CALLWNDPROC)` 或 `SetWindowLongPtr` 挂一个只在本进程生效的窗口过程，`SendMessageTimeout` 一条自定义 `WM_APP` 消息；回调在游戏 UI/主线程执行，参数放在预分配的静态槽里 | 最接近 UI 自己的调用上下文，不需要 `il2cpp_thread_attach`；风险是重入（不要在消息回调里分配/加锁/写日志） |
| 工作线程 + attach | 需要先定位内部的 `il2cpp_thread_attach`/`il2cpp_domain_get`（无导出，只能特征码），再调用 | 参考实现疑似这么做，但没有锁/GC 证据；定位成本高 |
| 点击耦合（仅实验） | 在 `watch-probe` 的 VEH 命中处理器里「顺手」执行调用，借游戏自己的点击时机 | 只能用于定位实验，不能进产品 |

无论哪种方案，**都不允许在回调里做堆分配、日志、等待或递归异常处理**；命令参数、结果和错误码必须走预分配的原子变量。

### 3.5 入口白名单的数据结构

在 #127 的 `VerifiedWearEntry` 基础上增加两个字段（示意）：

```rust
struct VerifiedWearEntry {
    class_name: &'static str,      // 7.2 混淆名，如 "HDAGEENEGPJ"
    method_name: &'static str,
    entry_rva: u32,                // 与 PE 时间戳一起钉死
    parameter_count: usize,        // 2
    is_static: bool,
    object: ObjectSource,          // Singleton(key) / LiveInstance / Static
    thread: ThreadRequirement,     // GameMain / WorkerAttached
    returns_bool: bool,
}
const VERIFIED_WEAR_ENTRIES: &[VerifiedWearEntry] = &[]; // 仍为空，直到 B/C 拿到证据
```

入口 RVA 与 `PINNED_PE_TIMESTAMP` 双重校验：PE 时间戳不符、入口字节与记录的特征字节不符，都直接 fail-closed，不尝试调用。

## 4. 风险与前提

| 风险 | 说明 | 缓解 |
|---|---|---|
| 反作弊 | 代理本身已是注入 DLL；再增加「非 UI 触发的写操作」会提高行为层风险。参考实现也走进程内调用，说明模式不新鲜，但不能承诺不封号 | 测试账号/测试窗口；单次、低频；不在主账号首试 |
| 线程/锁 | 装备数据可能被游戏线程访问；在工作线程改会造成竞态或崩溃 | v1 强制主线程；回调内不加锁不分配 |
| 参数顺序 | 若把角色 GUID 与实例 GUID 传反，服务端会拒绝或产生非预期错误 | 先只对一个角色、一个花部位；调用前记录双 GUID；调用后立即只读比对 |
| 无服务端确认 | 本地调用成功 ≠ 服务器接受；参考实现也不检查返回值 | 调用后等待 `AvatarEquipChangeNotify`/快照变化；最后必须重登验证 |
| 回滚 | 若新装备已生效而回滚失败，会留下半更新 | 只在「原实例存在」时回滚；原部位为空时明确报告「未自动清空」；失败即停 |
| 版本漂移 | 入口 RVA、类名、字段偏移都随版本变化 | PE 时间戳 + 入口特征码双校验；未验证构建 fail-closed |

## 5. 真机需要老板做什么

前提：老板明确同意，并指定测试账号或明确接受主账号风险。

1. **一次写点窗口（约 2 分钟，只读语义）**：启动游戏并注入带 `watch-probe` 的 agent → 打开「角色 → 圣遗物 → 花部位替换」 → 点一次「装备」 → 读 `%TEMP%\genshin_go_watch_probe.txt`。这一步不改数据，只回答「谁写了 `AvatarData+0x68`」。
2. **离线收口（不需要游戏）**：用写点 RIP 在 329,755 条直接调用边里反查调用者，配合反汇编确认参数与返回，写进白名单。
3. **单件换装窗口（约 10–15 分钟）**：进入大世界、停在安全位置；由启动器下发一次「只给当前角色的花部位换一件指定圣遗物」；agent 记录调用前后快照；若失败立即换回原装备并停止。
4. **重登验证**：退出到登录界面重新进入，确认装备仍在；这一步是「服务器确认」的唯一可信证据。
5. **异常即停**：出现反作弊提示、崩溃、断线、装备部位异常，立即关闭游戏并保留 `%TEMP%` 报告，不重试。

本轮不执行第 1–4 步中的任何一步；等待协调者/老板批准。

## 6. 未决问题

1. 7.2 的 `AvatarEquipChangeNotify` 内部通知类型值（`notify+0x22`）需要一次真实换装的通知对象才能读出。
2. `watch-probe` 上一次 `hits=0` 可能是「先 Remove 再 Add」「替换整个 List」「写别的容器」或「客户端只发请求」；下一轮应同时监视 `avatar+0x68`（列表指针）与列表元素，并在命中后立即停。
3. 若写点最终落在原生 `.text`（非 il2cpp 段），说明装备提交走的是原生层，届时需要改分析目标（目前所有证据都指向托管层）。
4. 参考实现的名字映射是版本加密的；即使我们拿到它的运行时内存，也只能得到「7.2 的混淆名 → 方法」这一条映射，不能替代我们自己的验证。

## 7. 复现命令（离线）

```powershell
# 1) 方法表 -> 入口 RVA 列表（已有产物）
Get-Content "$env:TEMP\genshin_go_wear_method_map.txt" |
  Select-String 'entry=YS\+0x' | ForEach-Object { $_.Matches[0].Value }

# 2) 反汇编任意方法（镜像基址 0x140000000）
$o = "C:\Program Files\LLVM\bin\llvm-objdump.exe"
$s = 0x140000000 + 0x107CC240
& $o -d ("--start-address=0x{0:x}" -f $s) ("--stop-address=0x{0:x}" -f ($s + 0x1800)) `
  "C:\Program Files\Genshin Impact\Genshin Impact Game\YuanShen.exe"

# 3) 本轮统计产物（不入库）
#    %TEMP%\gg_feats.tsv            逐方法特征（tab 分隔）
#    %TEMP%\gg_feats.tsv_edges.txt  329,755 条直接调用边
#    %TEMP%\gg_item_callers.txt     ItemModule 直接调用者
```

## 附录 A：本轮结论与原文档的差异

| 旧结论 | 本轮修正 |
|---|---|
| RTTI 的 `bool (Avatar::*)(u64,u64)` 是「游戏方法签名旁证」 | 它是第三方 C++ 门面的签名；只能作为「双 GUID 语义」旁证，不能当作游戏方法签名 |
| 「65 个候选里没有 (u64,u64)->bool」 | 扩大到全库 12,054 个已编译方法：双参数样貌 2,601、布尔返回 250、混淆类 175，仍无唯一语义候选；并且解释了原因（门面签名、间接调用、快照不完整） |
| 「PlayerModule 分发器没有换装请求发送路径」 | 确认它是 202 分支的服务器通知路由器；保留为「通知反查」锚点 |
| 「参考实现无法作为第一方入口证据」 | 更精确：它的*调用形态*可用（双 GUID + 进程内 + attach），*入口地址与参数顺序*不可静态恢复 |

## 附录 B：真机第一步最小执行清单（待批准，未执行）

目标：用一次**只读**窗口回答「谁写了 `AvatarData+0x68` 的花部位元素」，拿到 `hit_rip` 后离线反查调用者，把换装入口钉死。本轮不调用任何游戏方法、不写装备、不联网。

### B.1 启动前检查（缺一不开始）

- 老板明确同意本次窗口，并指定账号/时段；已确认是否允许在主账号上做。
- 游戏已登录并进入大世界（不停在登录界面或加载页），角色与圣遗物界面可打开。
- 当前角色花部位**已装备**一件圣遗物；空位无法定位下标，直接换一个有装备的部位或角色。
- 使用带 `watch-probe` 的 agent：`./scripts/build-agent.ps1 -Release -Destination <启动器目录> -Features watch-probe`；记录构建时间与 SHA256（上一版 `83232149…4EBED1`，重建则用新值）。
- 确认报告路径 `%TEMP%\genshin_go_watch_probe.txt` 可写；开始前删除旧报告，避免误读。
- 关闭其它注入工具、调试器、帧分析工具（避免抢占 Dr 寄存器或 VEH）。
- 先做一次只读基线并落盘 `%TEMP%\genshin_go_watch_baseline.txt`：角色 GUID、花部位实例 GUID、指纹、当前队伍/场景。
- 同一游戏进程只开一个监视窗口、只装一个 VEH；不并行、不重复触发。

### B.2 目标地址怎么选

1. 从当前快照取目标角色的 `AvatarData`（`LOPOKBINJOP`）。
2. `list = *(avatar + 0x68)`；用 `list_layout` 从类字段解析 `_items` 偏移；`items = *(list + _items_off)`。
3. `index` = 该角色花部位当前 GUID 在 `list` 中的下标。
4. **装载前校验** `*(items + 0x20 + index*8) == 花部位 GUID`；不相等就不装载。当前 `watch-probe` 在找不到索引时会回退 `index=0`，这是一个已知弱点：重建时应改为「找不到即拒绝」，本轮执行时人工核对报告里的 `index/guid` 是否自洽。
5. 监视地址 `watch = items + 0x20 + index*8`（唯一一个 8 字节写监视）。
6. 只对一个游戏逻辑线程装载（优先栈里出现 `GameManager.Update` / `LFEMMJADHPE.Tick` 的线程）；报告里的 `self_test` 必须是 `ok`，否则不点「装备」。
7. 若第一轮 `hits=0`：不在同一次运行里换目标重试；关闭游戏后改为「同时监视 `avatar+0x68` 指针与列表元素」再申请第二个窗口。

### B.3 命中后要保存的字段

- 整个报告文件原样保留，另存带时间戳的副本（例如 `genshin_go_watch_probe_20261207_1530.txt`）。
- 必存字段：`target`（avatar/list/items/index/guid）、`watch_element`、`self_test`、`watched_thread`、`veh_install/arm`、`restored/hits`、`hit_rip=YS+0x…`、`tid`、`rsp`、`hit_code`（命中指令前后 48 字节）、`hit_stack`。
- 人工补记：点击的本地时间、角色/部位/新选圣遗物 GUID、界面是否出现装备成功提示。
- 把 `hit_rip` 的 RVA 与 `%TEMP%\genshin_go_wear_method_map.txt` 对齐，记录最近的 `类.方法`；若落在原生 `.text`（RVA < 0x6D2B000），记录 RVA 与所属模块，不强行套托管方法。
- 若报告出现 `warning=veh_left_installed`，视为未恢复，直接按 B.5 中止。

### B.4 结束后的恢复与验证

1. 30 秒窗口自然结束；确认报告含 `restored=true` 且没有 `warning=`。
2. 无论是否命中，先正常退出游戏（不在同一进程里继续实验），确认 `YuanShen.exe` 已退出。
3. 重新启动游戏做一次只读快照，确认花部位仍是原实例、GUID 与指纹未变；本轮不应有任何写入，若发现变化立即停止并上报。
4. 确认无残留：任务管理器无 `YuanShen.exe`；若曾出现 VEH 恢复失败警告，重启系统后再进行下一轮。
5. 把报告、基线、`hit_rip` 对齐结果与结论落到下一轮的 `docs/validation/issue-128.md`。

### B.5 中止条件（任一出现立刻停手并关闭游戏）

- 出现反作弊/安全提示、游戏崩溃、卡死、黑屏或断线重连。
- 报告 `self_test != ok` 或 `arm != ok`。
- 报告 `warning=veh_left_installed` 或 `restored=false`。
- 装载前校验失败（监视地址内容与当前花部位 GUID 不一致）。
- 监视期间角色数据异常、装备部位变化（本轮不应发生）。
- 30 秒内 `hits=0` 且重复两次仍为 0：停止这条线，不换目标硬试。
- 老板或协调者要求停止。
