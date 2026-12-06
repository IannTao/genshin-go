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
- 老板随后选择路线 1（他手动换一件圣遗物、我们只读捕获换装调用栈）。该路线的只读 ETW 采样脚本落在 [`scripts/capture-wear-stack.ps1`](../../scripts/capture-wear-stack.ps1)；老板已执行并产出 605 MB 的 `%TEMP%\genshin_go_wear_trace.etl`，本轮完成逐帧 RVA 栈解析（1.41M 个含 YuanShen 帧的样本）并叠加了 25,924 条方法的复扫结果，定位到与 10 次点击严格吻合的 `OHDINDGBLPP.PPHIEGKJKMG`（0x134A90D0），但反汇编显示它是 UI 列表查找而不是写入/发送；入口仍未确认，也没有任何写入，详见文末两节。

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
2. **动态确认调用链**：在老板同意的窗口内，用只读 ETW CPU 栈采样或第一方诊断钩子，捕获一次手动换装（游戏 UI 点击或参考工具）期间的调用栈，映射到 `il2cpp` 方法与 RVA；这是不写游戏内存的前提下最可靠的入口确认方式。具体脚本与操作协议见文末「路线 1」一节。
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

### 路线 1 准备与回归（2026-12-06 16:00 前后）

- 新增 [`scripts/capture-wear-stack.ps1`](../../scripts/capture-wear-stack.ps1)：只在内核 ETW 层采样（`PROFILE` 栈采样 + 网络事件），脚本自带管理员检查、`xperf -m` 点击窗口标记，并在同一次执行里串上「换装后只读复扫」。
- `agent/src/live/mod.rs` 的只读扫描新增 `GENSHIN_GO_WEAR_FULL_METHODS=1` 开关：额外写出 `%TEMP%\genshin_go_wear_method_map.txt`（每行 `entry=YS+0x...` 的完整方法表）；不设置该变量时输出与之前一致，行为不变。
- `cargo test --locked -p genshin-go-agent --lib`：24 passed / 0 failed / 2 ignored。
- `cargo clippy --locked -p genshin-go-agent --all-targets -- -D warnings`：通过。
- `./scripts/check-windows.ps1`（退出码 0）：`cargo fmt --check`、零宽字符与文档链接检查、clippy、`cargo test --locked --lib`（347 passed / 6 ignored）、资料包/Issue/子任务脚本离线检查、`nsh check` 与 `nsh test` 及隔离夹具（71 passed / 0 failed）全部通过。
- 未执行 ETW 采样、未做任何写入；#125 仍待老板完成一次手动换装采样。

## 只读与范围声明

- 未调用 `WriteProcessMemory`、未创建远程线程、未注入 DLL、未修改游戏文件或账号状态。
- 未联网、未伪造服务器请求、未调用或打包第三方 `ApiServer.dll`。
- 未勾选 #125 的真实客户端写入验收项；#125 保持打开，#85/#86 的实机穿戴项继续按原约定处理。

## 路线 1：手动换装期间的只读 ETW 采样（已备好，待老板执行）

老板选择路线 1：他手动在游戏里穿一件圣遗物，我们只读捕获这次换装的调用栈。下面是本轮准备的采样方法、操作协议与后续分析步骤。

### 采样手段与参数

只用 Windows 自带的 ETW（`C:\Program Files (x86)\Windows Kits\10\Windows Performance Toolkit\xperf.exe`，本机版本 `10.0.26100`），不打开游戏进程句柄、不读写游戏内存、不注入：

```text
xperf -SetProfInt 1221
xperf -on PROC_THREAD+LOADER+PROFILE+NETWORKTRACE -stackwalk Profile ^
      -BufferSize 1024 -MinBuffers 64 -MaxBuffers 512 -MaxFile 4096 ^
      -FileMode Sequential -f %TEMP%\genshin_go_wear_trace.raw.etl
```

- `PROFILE`：CPU 采样；`-SetProfInt 1221` 把采样间隔压到 0.1221 ms（约 8.2 kHz，xperf 允许的 [1221, 10000000] 下限），尽量命中短促的点击处理路径。
- `PROC_THREAD+LOADER`：进程/线程与模块加载事件，用于从同一份 trace 取 `YuanShen.exe` 基址和线程归属。
- `NETWORKTRACE`：网络收发事件，用于把「这次换装请求」的时间和采样栈对齐。
- `-stackwalk Profile`：采样事件带用户栈+内核栈。

脚本在 baseline 与点击窗口分别写入 `xperf -m` 标记（`genshin-go baseline start` / `click window start` / `click window end`），分析时可用 `-range` 只取点击窗口。

### 操作协议（老板）

1. 进入游戏，打开「角色 → 圣遗物 → 选择/替换」，停在「装备」按钮前，先选好一件要换上的圣遗物。
2. 用「以管理员身份运行」的 PowerShell 执行：

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\capture-wear-stack.ps1
   ```

3. 按回车后前 20 秒保持界面不动；看到「现在开始」后每约 3 秒点一次「装备」，共 10 次；不要移动镜头、不要关闭界面。60 秒后脚本自动停止并合并 trace。
4. 脚本随后自动生成 `profile` / `stacks` 汇总，并提示是否继续「换装后只读复扫」（约 6-7 分钟，可离开）。复扫会把本次实际编译的方法导出成完整方法表。

### 为什么采样后必须复扫

IL2CPP 的方法入口（`MethodInfo::methodPointer`）是**首次调用时才写入**的。上一轮快照中 `MonoRelicSelectEquipDialog`、`LOPOKBINJOP`、`CJJDJJNDMEP`、`NetworkManager` 的方法数都是 0，正是因为没打开过弹窗、没走过换装路径；这也解释了「打开弹窗后重扫」为何是上一节列出的首要解除条件。

老板点过「装备」之后，这条链上的方法会被编译并出现在方法表里。此时复扫（`scripts/capture-wear-stack.ps1` 的第二段）就能把采样栈中的 RVA 映射回「类名.方法名」，再配合离线反汇编确认参数、调用约定和线程要求。复扫新增的 `GENSHIN_GO_WEAR_FULL_METHODS=1` 会额外输出 `%TEMP%\genshin_go_wear_method_map.txt`，内容是全部非空类的 `entry=YS+0x...` 行（RVA + 类名 + 方法名），可直接当符号表用。

### 栈帧到 RVA 的换算

同一 trace 中采到的帧是进程虚拟地址；模块基址每轮启动随机（ASLR），必须从这一份 trace 里取，不能沿用上一轮的 `0x7FF709B40000`：

```text
rva = frame_va - YuanShen_image_base
```

`YuanShen_image_base` 可从 trace 的 `ImageLoad` 事件（`LOADER` 标志）读取，或在管理员 PowerShell 里 `(Get-Process YuanShen).MainModule.BaseAddress` 读取；两者应一致。换算后与方法表的 `YS+0x...` 直接比对。

### 后续分析步骤（拿到 trace 后）

1. `xperf -i trace.etl -a stack -process YuanShen -butterfly 3 -o stacks.txt`，先看 call tree 是否按 `模块+偏移` 展开；如果需要逐样本栈，用 `xperf -i trace.etl -o dump.csv` 导出原始事件（`Stack` 列）。
2. 用 `xperf -m` 标记切出点击窗口，对比 baseline 与点击窗口的「冷帧」：重复出现的渲染/空闲帧剔除，只在点击窗口里出现、且三次点击都复现的帧即换装路径候选。
3. 把候选帧 RVA 与 `genshin_go_wear_method_map.txt`、已有 4,196 条 `class.method` 映射、`## OBJECT METHOD TABLES` 交叉比对；对无名称的候选，用 `llvm-objdump`（`C:\Program Files\LLVM\bin\llvm-objdump.exe`，镜像基址 `0x140000000`）离线反汇编，确认是否构造换装请求、是否调用装备管理器、参数是否包含角色 GUID 与实例 GUID。
4. 只有「栈证据 + 反汇编」同时指向同一个入口，才进入 `wear.rs` 实现与「只换花部位」的最小写入实验。

### 本轮状态与卡点

- 采样脚本、复扫开关（`GENSHIN_GO_WEAR_FULL_METHODS=1`）与完整方法表导出已实现；脚本本身是只读操作。
- 老板已用 `pwsh` 执行过采样，产出 `%TEMP%\genshin_go_wear_trace.etl`（605 MB，15:43:48），本轮已完成栈级解析，结果见下一节。
- 入口仍未确认：栈里还没有把「换装回调」与其它 UI/网络刷新区分开的唯一证据；也仍未生成装备备份、没有改任何字段、没有实现真实写入路径；`agent/src/live/wear.rs` 维持 fail-closed，#125 保持打开。
- 解除卡点需要一次**换装后的只读复扫**（不是再采样），把点击后已被 IL2CPP 编译的圣遗物弹窗方法映射成类/方法名，再与已有栈帧交叉。

## 采样结果：605 MB ETL 的栈级解析（2026-12-06）

老板用 `pwsh` 执行采样脚本后，`%TEMP%\genshin_go_wear_trace.etl` 为 634,388,480 字节（15:43:48）。本轮没有再次采样，直接离线解析这份 trace。

### 为什么不能直接用 xperf 的分析输出

- `xperf -i trace.etl -a stack -process YuanShen -butterfly 3` 在没有符号（YuanShen 无 PDB）时只输出 `YuanShen.exe!***unknown***`，按模块聚合，拿不到 RVA。
- `xperf -i trace.etl -a dumper` 的 `SampledProfile` 行只给采样叶子的绝对地址；逐帧的 `Stack` 行虽然存在，但同样没有模块基址/RVA，且完整 dump 约 4 GB 以上。

因此本轮写了一个只读的 ETW 解码器，直接读 `EVENT_RECORD`，确认了这份 trace 的实际布局（与文档常见描述不同，务必按实测）：

- 内核 logger 的栈事件 `EventDescriptor.Id = 0`，payload 为：
  - `u64` 采样时间戳；
  - `u32` 进程 ID（实测 `0x74E0` = 29920）；
  - `u32` 线程 ID（实测 `0x25F4` = 9716）；
  - 之后是 `u64[]` 绝对地址，叶子在前。
- 模块表来自 trace 开头的 `ImageId` 事件：payload 为 `u64 image_base`、`u32 image_size`、`u32 time_date_stamp`，随后是 UTF-16 模块路径；`ImageId` 的 `EVENT_HEADER.ProcessId` 就是加载进程。

解码器输出（`%TEMP%\opencode\etw-out\`）：

| 文件 | 内容 |
|---|---|
| `gg_samples.txt` | 每行 `时间戳\t线程\tRVA,列表`（只保留 YuanShen 帧），164 MB |
| `gg_frames.csv` | 每个 RVA 的命中数、时间簇数、线程 |
| `gg_net_sends.txt` | 经过 `ws2_32`/`mswsock` 的采样栈（含模块名） |
| `gg_wndproc.txt` | 经过 `user32.dll` 的采样栈（窗口消息路径） |
| `gg_named.txt` | 用 15:02 旧方法表标注后的方法命中与冷帧 |

### 解析结果

```text
pid=29920 base=0x7FF709B40000 size=0x1B65F000
trace events=6,297,432
栈事件=1,890,279   含 YuanShen 帧的样本=1,409,734   最大栈深=66   时间跨度=81.29s
不同 YuanShen 帧=98,256（其中 RVA≥0x6D2B000 的 il2cpp 帧=32,602）
```

这次终于拿到了逐帧 RVA：栈帧是绝对地址，减去同一 trace 的 `ImageId` 基址 `0x7FF709B40000` 即得 RVA；与 15:02 扫描时的基址一致（游戏进程 29920 自 14:12 起未重启）。

### 交互窗口可以从 trace 本身看出来

按 `user32.dll` 栈样本的密度分秒统计：

```text
 0–23s  约 20–30 个/秒     （baseline，界面静止）
24–77s  约 100–180 个/秒   （老板在界面里操作）
78–81s  回落到约 29–34 个/秒（操作结束）
```

这给出了本轮采样的真实操作窗口约 **24–77 秒**，与脚本的 20 秒 baseline + 60 秒点击窗口吻合，可作为下一轮切窗口的依据。

### 已能确认的事实

- 旧方法表（4,196 个可读方法）里，换装路径上真正被采样到的只有少数几个：
  - `HDAGEENEGPJ.HEOPEODMKJP` 累计 204 次、`PEPHKLMMLBC` 162 次、`OCFFOPJPACH` 12 次（`ItemModule`，混淆名）；
  - `Miscs.GetAvatarEquipPattern` 23 次。它的样本出现在 4.8s、5.9s 等 baseline 时段，说明它是装备面板刷新/显示字符串构造，**不是点击回调**；
  - `PlayerModule` 的 `u16` 分发器 `0x107CC240` 在整段 trace 里只命中 3–4 帧（`0x107CC58C` 3 次、`0x107CD8AF` 4 次），说明这类短回调被 8 kHz 采样命中的概率很低。
- 网络侧的发送栈可以稳定抓到：网络线程 32608 通过 `ws2_32 → mswsock → ntdll` 发送，单条链约 1,717 个样本；但它是收发循环，不能区分「换装请求」和「其它请求」。
- 服务端通知的处理链能看到 `NBOJKDMGIEF`（29 个方法）与 `132D6xxx/132ECxxx` 一带，但热门方法 `EKNALBDDJGM`(921)、`PGKDDDOAHLE`(732)、`HJBKJLHLDKK`(737) 是所有包共用的分发，冷方法里没有出现「只出现约 10 次」的明显换装响应处理。

### 卡点：栈有了，名字没有

15:02 的扫描发生在老板这次操作之前，`MonoRelicSelectEquipDialog`、`AvatarEquipSlot`、`VCAvatarEquipController`、`LOPOKBINJOP`、`CJJDJJNDMEP` 等类当时方法数为 0。IL2CPP 的方法入口是首次调用时才写 `MethodInfo::methodPointer`，老板点过「装备」后这些方法已被编译；本轮缺少的正是**把这些方法映射回 RVA** 的那次复扫。

拿到方法表后，下一步是机械的：

1. 在 `gg_samples.txt` 中取 24–77s 窗口内、命中数 ≤ 50、时间簇 6–16 的帧；
2. 用新方法表把帧 RVA 落到 `MonoRelicSelectEquipDialog` / 相关 `ItemModule` 方法上；
3. 对落在弹窗类里的候选做 `llvm-objdump` 反汇编，确认它是否读取角色 GUID + 实例 GUID、是否构造并发送换装请求；
4. 只有「栈 + 反汇编」同时成立才进入 `wear.rs` 与只换花部位的最小写入实验。

复扫命令（只读，约 6–7 分钟，游戏保持运行、PID 不要重启）：

```powershell
cd C:\Users\tyc\orca\workspaces\Genshin-Go\125
$env:GENSHIN_GO_RO_PID = "29920"
$env:GENSHIN_GO_WEAR_FULL_METHODS = "1"
cargo test --locked -p genshin-go-agent --lib -- --ignored --nocapture live_wear_entry_scan_running_process
```

产物是 `%TEMP%\genshin_go_wear_entry_scan.txt` 与 `%TEMP%\genshin_go_wear_method_map.txt`；后者每行是 `entry=YS+0x...` + 类名 + 方法名，直接与 `gg_samples.txt` 的 RVA 对齐。

### 本轮结论

- 采样链路与栈解码已经打通：这是 #125 第一次拿到 YuanShen.exe 的逐帧 RVA 栈，且方法可重复。
- 但换装入口仍未确认，因此没有写入、没有生成备份，`wear.rs` 保持 fail-closed，#125 保持打开。
- 下一步只需要老板跑一次上面的只读复扫（不采样、不写游戏），把弹窗方法名补上即可继续定位。

## 复扫后的映射结果：点击指纹找到了，写入入口仍无法唯一确认

老板随后完成了只读复扫（348.75 s，1 passed）：

```text
%TEMP%\genshin_go_wear_method_map.txt   25,924 行
%TEMP%\genshin_go_wear_entry_scan.txt   classes=123,454 methods=25,924 method_matches=2
```

复扫前（15:02）methods=25,920，复扫后只多 4 个方法；`MonoRelicSelectEquipDialog`、`VCAvatarEquipController`、`MonoEquipOverviewPage`、`AvatarEquipSlot` 仍然是 **0 方法**。所以 0 方法不是「没打开弹窗所以没懒编译」，而是这些 MonoBehaviour 的 `klass+0x98` 方法表在本进程里确实为空，无法靠复扫拿到它们的回调名。

### 用全量方法表扫出的点击指纹

按「叶子方法 + 24 s 之后 + 6–16 个时间簇」扫描 1.41M 个样本，唯一与 10 次点击严格吻合的是：

```text
OHDINDGBLPP.PPHIEGKJKMG  RVA 0x134A90D0
149 个样本，恰好 10 个时间簇：
28.37 34.26 40.42 45.17 51.04 55.18 59.92 67.26 73.47 81.11 s
```

老板确认点击发生在 15:43 前后、全程不到一分钟，与这 10 个簇（trace 起点约 15:42:27）一致。`OHDINDGBLPP` 是一个 626 方法的混淆类，该类在整段 trace 里只有 5 个方法被采样到，其中 `PPHIEGKJKMG` 的 10 簇是最干净的「每次点击一次」信号。

### 反汇编该指纹：是列表查找，不是写入/发送

`0x134A90D0`（入口基址 `0x140000000`）：签名 `bool f(this, int)`，`rdx` 是 32 位参数。流程：

1. 取 `this+0x80`，按 `List<T>.Enumerator` 结构遍历（`MoveNext` 在 `0x1593859b0`）；
2. 对每个元素检查 `+0x28`、`+0x30` 两个指针非空；
3. 读状态：`+0xd0 → +0x38`，否则 `+0xfc`，要求等于 `2`；
4. 调用 `0x150012d20(element)` 取一个 id，再按 id 查全局表（`0x14e479840`）；
5. 对命中对象的 `+0x50` 和 `+0x18` 两个子对象调用 `0x1545e9910(subobj, arg, 0, 0)`，任一返回 true 即整体返回 true。

这是「按槽位/类型在 UI 列表里找条目」的命中/查找逻辑：不构造请求、不写 `AvatarData+0x68`、不调用装备管理器或网络发送。它更像换装响应回来后的 UI 行刷新，而不是点击时的请求发送。

其它被采样到的相关方法也都是只读查表：

- `HDAGEENEGPJ.PEPHKLMMLBC`（`0x10807640`，ItemModule）：在 28.22/34.14/44.94/81.00 s 出现；反汇编是按 `u64` 键的字典查找（hash 桶遍历 + 数组索引），即 guid → item；
- `Miscs.GetAvatarEquipPattern`（上一轮已确认）在 4.8 s、5.9 s 等 baseline 时段就出现，与点击无关。

### 为什么仍不能确认写入入口

- 点击时刻的预窗口（簇中心前 250 ms）里，出现频率高、命中数低的帧**全部落在 native `.text`（RVA < 0x6D2B000）**，即引擎输入/事件分发代码，没有映射到托管方法；托管侧只剩下通用的 `CinemachineBrain` / `Scheduler` / `CameraStateMgr` 帧。
- 弹窗回调所在的 MonoBehaviour 类方法表为 0，无法用类.方法名把它与其它 UI 刷新区分开。
- 游戏主线程上的请求构造/入队代码很短，8 kHz 采样下每次点击只能命中个位数样本，且与 UI 刷新混在同几个时间簇里，无法单凭栈结构区分「选遗物」与「点装备」。

因此本轮**没有唯一候选入口**：不满足「栈证据 + 反汇编」同时成立的条件，所以没有实现 `wear.rs`、没有生成装备备份、没有任何写入。

### 解除卡点的下一步

1. 在只读扫描里增加一次「全量 method_def → method_info」导出：按 type_def 的 `methodStart`/`methodCount` 遍历 method_def 名称，再用 `method_info + 0x30 = method_def` 反查入口指针。这样不依赖 `klass+0x98`，可以拿到 `MonoRelicSelectEquipDialog` 等 UI 类的方法名与 RVA；拿到后与本次 `gg_samples.txt` 的 10 簇直接对齐即可确认回调。
2. 或者等第一方代理能在进程内运行时，做一次只读的「函数入口列表 + 调用方」核对，避免只依赖采样。

在入口被反汇编唯一确认之前，#125 继续保持打开，不进行任何写入。
