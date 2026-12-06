# #125 真实换装写入入口定位与只读反汇编记录

验证日期：2026-12-06。验证对象：国服官服原神 `7.2.0` 客户端（`YuanShen.exe`，PE `TimeDateStamp=0x6AD886FB`，PID `29920`，已登录大世界）上的第一方代理换装入口定位。本文档记录已完成的只读定位、离线反汇编、候选筛选与卡点；**未执行任何写入实验**，原因见「为什么没有做写入实验」。

> 安全声明：本轮只使用管理员 `OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION)` 与 `ReadProcessMemory` 读取游戏进程，另外用 `llvm-objdump` 离线反汇编 `YuanShen.exe` 与本地参考工具二进制。没有调用 `WriteProcessMemory`、没有创建远程线程、没有注入 DLL、没有联网、没有修改游戏文件或账号状态，也没有把第三方二进制打包进仓库。

## 结论摘要

- 7.2.0 的换装写入入口**没有被可靠确认**：方法名混淆、关键类方法表在当前进程为 0（IL2CPP 懒初始化/未命中运行时类实例），15:15 的进程内字符串/名称反解扫描也只反解出两个已知的只读方法，现有只读数据无法在不猜测的前提下给出唯一入口、参数、调用约定与线程要求。
- 名称过滤只命中 2 个方法：`Miscs.SelectEquipTargets`（RVA `0x131C4640`）与 `Miscs.GetAvatarEquipPattern`（RVA `0x131E86D0`）。离线反汇编确认二者都是只读的列表筛选/装备模式字符串构造，不是写入入口。
- 读取了 89,746 个类型定义槽位与运行时类型信息表，共 113,449 个唯一运行时类、12,489 个可读出名称的方法；`LOPOKBINJOP`（AvatarData，74 字段）、`CJJDJJNDMEP`（ReliquaryItem，5 字段）、`MonoRelicSelectEquipDialog`、`NetworkManager` 在当前快照中方法数均为 0，无法取得其方法名/方法体关联。
- `HDAGEENEGPJ`（ItemModule）可读出 64 个方法（16 字段），除 `Init` / `InitByLocalData` / `ClearOnBackHome` 外均为 11 位混淆名；`PlayerModule`（`HBIJFOJIFAH`）只有 1 个方法（RVA `0x107CC240`），是一个按 `+0x22` 的 `u16` 分派约 200 个处理分支的通知分发器，但没有找到换装请求发送路径。
- 本地参考工具 `ApiServer.dll` 的 RTTI 中出现 `Avatar::SetRelic(unsigned __int64, unsigned __int64) -> bool` 的成员函数指针签名，可作为“两个 GUID 的换装调用”方向的旁证；但该二进制是第三方加壳参考实现，未使用、未打包，不能作为第一方入口证据。
- 按老板条件第 3 条「执行前确认候选入口已由离线反汇编证明（参数、调用约定、线程要求）；不确定就不要写」，本轮**没有执行最小写入实验**，#125 保持打开。

## 只读扫描方法与产物

在 `agent/src/live/mod.rs` 新增 ignored 只读测试 `live_wear_entry_scan_running_process`，并在 `agent/src/live/il2cpp.rs` 增加运行时类型信息表读取：

- 类型定义表：`*(YuanShen + 0x05BC8F18)`，89,746 槽位。
- 运行时类型信息表：`tbl1 = *(YuanShen + 0x05BC8AD8)`，`arr = *(tbl1 + 8)`，`arr + index*0x20 + 0x18` 为运行时 `Il2CppClass*`。
- 完整运行时类型信息表：`*(YuanShen + 0x05BC8F10)`，槽位数 = `*(u32*)(*(YuanShen+0x05BC8EE0)+0x8C) + 0xCE67355C`（本机约 69 万）。
- 对每个类读取方法表（`klass+0x98`、`klass+0xC2`）、字段表、类名，并输出：
  - 方法名含 `equip/relic/wear/artifact/reliquary` 的方法；
  - 类名字段含 `equipGuid/equipList/equipType/wearEquip/avatarGuid/relicGuid/itemGuid` 的类、字段偏移与全部方法；
  - 单例、物品对象类、实体对象类的完整字段/方法表；
  - 方法名含 `equip/relic/wear/send/req/rpc/packet/network` 的对象方法。

执行命令（管理员 PowerShell，游戏已登录大世界）：

```powershell
cd C:\Users\tyc\orca\workspaces\Genshin-Go\125
$p=(Get-Process YuanShen | Select-Object -First 1).Id
$env:GENSHIN_GO_RO_PID="$p"
cargo test --locked -p genshin-go-agent --lib -- --ignored --nocapture live_wear_entry_scan_running_process
```

产物：`%TEMP%\genshin_go_wear_entry_scan.txt`。本轮最后一次快照头：

```text
pid=29920 base=0x7FF709B40000 pe=0x6AD886FB
type_defs=89746 unique_classes=123445 methods=25920
class_matches=358 method_matches=2 field_matches=14
```

最后一次（15:02:52）已合并 `metaTbl` 全量运行时类型信息表，唯一类数从 113,449 增至 123,445、可读方法数从 12,489 增至 25,920；下表四个关键类仍为 0，说明不是只缺一张表。

## 两个名称命中：均不是写入入口

### `Miscs.SelectEquipTargets`（RVA `0x131C4640`）

反汇编特征：

- 入参 `rcx/rdx/r8`，先把 `*(r8) = 0`，校验 `rdx`、`r8` 非空。
- 通过 `0x154705630` 分配容器，随后调用虚方法 `*0xf0(%rax)`，遍历并筛选/收集元素。
- 没有读取角色/实例 GUID，没有访问装备字段（AvatarData `+0x68`）或 ItemModule 字典，也没有调用网络发送。
- 直接调用者是同类的另一个方法（RVA `0x131C2962` 的尾跳），仍属于选择/筛选工具链。

结论：UI/推荐用的候选目标筛选工具，不是换装写入。

### `Miscs.GetAvatarEquipPattern`（RVA `0x131E86D0`）

反汇编特征：

- 只有一个入参（`rcx`），从 `globalStatic+0x11B20`、`+0x11BF8`、`+0x11B50` 等静态数组各取 5/6 个元素；
- 调用 `0x159a9c880` 组装数组/字符串，最后经 `0x14e2a5d60` 返回；
- 全部是读操作，没有 GUID 参数、没有装备字段写入、没有网络发送。
- 调用者（RVA `0x131E3418`）是一个更大的字符串/数组拼接方法，同样面向显示/模式比较。

结论：只读的装备模式/显示字符串构造，不是换装写入。

## 关键类方法表为 0 的原因与影响

最后一次扫描中：

| 类 | 角色 | 字段数 | 方法数 |
|---|---|---:|---:|
| `HDAGEENEGPJ` | ItemModule | 16 | 64 |
| `HBIJFOJIFAH` | PlayerModule | 100 | 1 |
| `CJJDJJNDMEP` | ReliquaryItem | 5 | 0 |
| `LOPOKBINJOP` | AvatarData | 74 | 0 |
| `MonoRelicSelectEquipDialog` | 圣遗物选择 UI | — | 0 |
| `NetworkManager` | 网络管理器 | — | 0 |

- `HDAGEENEGPJ` 的 64 个方法可读，说明 item module 已初始化；其余关键类的 `klass+0x98` 方法表指针在当前快照中不可用，不能按方法名/方法体建立“UI → 管理器 → 发送”的链路。
- 类型定义表与运行时类型信息表合并后仍有 0，说明不是简单的“表选错”；更可能是这些类的方法表尚未被 IL2CPP 懒初始化，或当前进程中的运行时类实例与类型定义表项不是同一份。打开圣遗物选择弹窗后重扫是首要解除条件。
- `PlayerModule` 的 `0x107CC240` 方法是一个 `u16` 分派器（`cmp` 常量约 200 个，命中后 `call` 不同处理函数）；它更像服务器通知分发，不是换装请求发送。没有在该方法体中发现对 ItemModule 方法（`0x1508...`）的调用。

## 参考工具 `ApiServer.dll` 的 RTTI 旁证

本地 `ApiServer.dll`（第三方参考工具，未打包、未调用）的反汇编字符串中出现：

```text
.?AV?$_Binder@U_Unforced@std@@P8Avatar@@EAA_N_K0@ZPEAV3@AEA_KAEA_K@std@@...
```

对应 C++ 成员函数 `Avatar::SetRelic(unsigned __int64, unsigned __int64) -> bool`，以及 `Avatar::GetAvatarData(ulong)`、`Avatar::GetRelics(ulong)`、`Avatar::HasRelic(ulong)` 等。该签名支持“入口接收角色 GUID + 实例 GUID、返回 bool”的方向，但：

- 它是第三方加壳实现，字符串/方法名在运行时才解密，静态无法得到它调用的游戏方法名；
- 项目 ADR-0013 明确不随包分发或调用该二进制；
- 因此只作为旁证记录，不作为 #125 的实现依据。

### 已执行的最后一次字符串/名称反解扫描（2026-12-06 15:15:04）

最新分支 `c8c7ea4` 在同一个 ignored 测试中增加了两步纯只读逻辑，已由老板在管理员窗口执行（测试耗时 383s，输出文件 `807,532` 字节）：

1. 扫描游戏进程可读内存中已解密的 IL2CPP 元数据字符串，收集名称含 `equip` / `relic` / `wear` / `reliquary` 的字符串及地址，输出 `## PROCESS EQUIPMENT STRINGS`；
2. 按 `method_def + 0x08 = name_address - METHOD_NAME_ADD` 找到 `method_def`，再按 `method_info + 0x30 = method_def` 找到 `method_info`，读取 `method_info + 0x08` 的入口指针，输出 `## RESOLVED EQUIP METHODS`。

该方案不依赖 `klass+0x98` 方法表是否初始化，可直接把 `OnEquip` / `SetRelic` / `EquipRelic` 之类的元数据名称映射到 RVA；如果老板执行，应在同一文件看到这两段。执行命令：

```powershell
cd C:\Users\tyc\orca\workspaces\Genshin-Go\125
cargo clean -p genshin-go-agent
$p=(Get-Process YuanShen | Select-Object -First 1).Id
$env:GENSHIN_GO_RO_PID="$p"
cargo test --locked -p genshin-go-agent --lib -- --ignored --nocapture live_wear_entry_scan_running_process
```

执行结果：

- 两段均已出现：`## PROCESS EQUIPMENT STRINGS` 与 `## RESOLVED EQUIP METHODS`。
- `## RESOLVED EQUIP METHODS` 仅反解出 2 个方法，仍是已知的 `Miscs.SelectEquipTargets`（RVA `0x131C4640`）与 `Miscs.GetAvatarEquipPattern`（RVA `0x131E86D0`），没有出现 `SetRelic` / `EquipRelic` / `OnEquip` / `WearEquip` 的入口。
- `## PROCESS EQUIPMENT STRINGS` 有 1,729 行，包含 `PlayerModule.RelicRecommend`、`ItemModule.RelicIterations`、`GoToRelicQuickEquipPage`、`OnGetRelicRecommendData`、`MonoRelicSelectEquipDialog` 等类名/UI 方法名/资源名，但这些字符串没有被解析成唯一的“写入装备”方法入口；其中多数是类名、字段名、资源路径或 UI 导航名，方法表仍为 0 的关键类也无法仅凭字符串定位方法体。
- 结论：字符串/名称反解没有给出可直接确认参数与线程要求的写入入口；维持“入口未确认，不做写入实验”。

## 最后一轮离线交叉引用结论（2026-12-06）

用 `c8c7ea4` 字符串段与已有方法表做离线反汇编，得到：

- `Miscs.SelectEquipTargets`（RVA `0x131C4640`）的直接调用者是 `Miscs.SelectOtherTargets`（RVA `0x131C2500`）中的尾跳（调用点 RVA `0x131C2962`）；`SelectOtherTargets` 本身是候选目标筛选/遍历，不是装备写入。
- `Miscs.SelectEquipTargets` 内部的虚调用槽位是 `*0xf0(%rax)` 与 `*0x4e8(%rax)`，形态与 `IEnumerable`/容器枚举一致；没有出现从角色 GUID 到 ItemModule/AvatarData 装备字段的写路径。
- `Miscs.GetAvatarEquipPattern`（RVA `0x131E86D0`）的调用者在 RVA `0x131E3418`，是字符串/数组拼接方法，只读取 `globalStatic+0x11B20/0x11BF8/0x11B50` 等静态数组；没有写装备或发送请求。
- 字符串段中的 `PlayerModule.RelicRecommend`、`ItemModule.RelicIterations`、`RelicIterationHelper`、`GoToRelicQuickEquipPage`、`OnGetRelicRecommendData` 等是元数据/资源/嵌套类型/UI 名称；对应的运行时 UI 类（`MonoRelicRecommendDialog`、`MonoRelicRecommendComponent`、`MonoRelicSelectEquipDialog` 等）在当前快照中方法表均为 0，无法从这些名称反解出方法体。`## RESOLVED EQUIP METHODS` 也只把 `SelectEquipTargets` 与 `GetAvatarEquipPattern` 两个方法名映射到了 RVA，没有映射出 `SetRelic`/`EquipRelic`/`OnEquip`/`WearEquip`。
- 因此无法确认“构造 `WearEquipReq` → 调用网络发送”或“调用装备管理器虚方法”的唯一链路；也没有可验证的参数形态、调用约定与线程要求。

## 为什么没有做写入实验

老板已明确同意一次最小写入实验，条件包括：

1. 先记录目标角色、部位、实例 GUID、指纹到 `%TEMP%` 备份；
2. 只换一个部位、只对当前角色；
3. 执行前确认候选入口已由离线反汇编证明参数、调用约定、线程要求，不确定就不要写；
4. 执行后立即只读读回比对，不一致或客户端异常立即停止；
5. 失败优先回滚；
6. 不联网、不伪造请求、不打包第三方二进制；
7. 崩溃或反作弊提示立即停止并报告。

本轮入口未满足第 3 条：没有唯一候选方法、没有参数/调用约定/线程要求的反汇编证据。若此时调用任何 `HDAGEENEGPJ` 混淆方法，属于猜测性写内存，可能崩溃或造成账号风险，因此**没有执行写入、没有生成装备备份、没有改任何字段**。这符合“不确定就不要写”的约定。

## 解除卡点的下一步

1. **打开圣遗物选择弹窗后重扫**：进入「角色 → 圣遗物 → 选择/替换」并停留在弹窗，再执行上面的扫描命令，重点看 `MonoRelicSelectEquipDialog`、`LOPOKBINJOP`、`CJJDJJNDMEP` 的方法表是否从 0 变为非 0；若变为非 0，优先分析弹窗的确认/装备回调，沿调用链找 ItemModule/AvatarData 方法。
2. **动态确认调用链**：在老板同意的窗口内，用只读 ETW CPU 栈采样或第一方诊断钩子，捕获一次手动换装（游戏 UI 点击或参考工具）期间的调用栈，映射到 `il2cpp` 方法与 RVA；这是不写游戏内存的前提下最可靠的入口确认方式。
3. **入口确认后再实现 `wear.rs`**：
   - 版本钉死类名/方法名/RVA；
   - 复用现有 `wear_from_snapshot` 的角色/实例/部位/指纹校验；
   - 线程要求确认后，在游戏线程或 `il2cpp_thread_attach` 的线程调用；
   - 调用前后只读快照比对，失败回滚或明确失败；
   - 保持逐件隔离、不重试、不判断预设/场景/队伍。
4. 完成上述步骤后再按老板条件做“只换一个花部位”的最小写入实验，并在本文档补充实验前后装备对比、副作用与回滚记录。

## 本轮验证记录

- `./scripts/check-windows.ps1`（退出码 0）：
  - `cargo fmt --check`、零宽字符检查、协作与技能文档链接检查通过。
  - `cargo clippy --locked --workspace --all-targets -- -D warnings` 通过。
  - `cargo test --locked --lib`：347 passed / 0 failed / 6 ignored。
  - 游戏资料包投影、Issue 同步、通用子任务发布脚本离线检查通过。
  - `nsh check`、NSH 根项目 `nsh test`：385 tests，379 passed / 0 failed / 6 skipped。
  - NSH 隔离夹具 `nsh check` 与 `nsh test`：71 tests，71 passed / 0 failed。
- `cargo test --locked -p genshin-go-agent --lib`：24 passed / 0 failed / 2 ignored（两个 ignored 均为需要管理员权限与运行中游戏的只读测试）。
- `cargo clippy --locked -p genshin-go-agent --all-targets -- -D warnings`：通过。
- `cargo fmt --all`：通过。
- 只读扫描：`%TEMP%\genshin_go_wear_entry_scan.txt`，快照头见上；未发生写入。

## 只读与范围声明

- 未调用 `WriteProcessMemory`、未创建远程线程、未注入 DLL、未修改游戏文件或账号状态。
- 未联网、未伪造服务器请求、未调用或打包第三方 `ApiServer.dll`。
- 未勾选 #125 的真实客户端写入验收项；#125 保持打开，#85/#86 的实机穿戴项继续按原约定处理。
