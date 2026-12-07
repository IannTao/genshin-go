# #128 真机第一步（只读写点监视）结果分析

分析日期：2026-12-07。对象：国服官服原神 `7.2.0` 客户端（`YuanShen.exe`，PE `0x6AD886FB`）与 `watch-probe` 实验 agent。老板已完成一次约 2 分钟的只读窗口。本文只做离线分析：没有启动游戏、没有注入、没有让老板再操作。

> 安全声明：本轮只读取报告文件与仓库代码，并在**独立测试进程**里复现 Windows 调试寄存器行为（不涉及游戏）；未调用任何游戏方法、未写游戏内存、未联网、未修改账号数据。

## 报告原文

```text
target avatar=0x70023851B00 guid=0xEE56F2E00000001 list=0x700247C1B60 items=0x70022D25CE0 index=0 watch_element=0x70022D25D00
watch_check expected=0xEE56F2E001CB442 actual=0xEE56F2E001CB442 source=snapshot_slot_guid+list_position validation=ok
self_test=false
watched_thread=47868 logic_frames=0 managed_frames=12 watch_element=0x70022D25D00
veh_install=ok arm=ok window_ms=120000
restored=true hits=0
hit=none
```

## 结论摘要

1. **`self_test=false` 是测试方法本身的缺陷，不说明 arm 失败。** 它在**当前正在运行的线程**上、且**不使能 Dr7 的 L0** 就写 Dr0：离线复现里，当前线程的写入要么被静默丢弃，要么直接报 `ERROR_NOACCESS`；挂起线程上「只写 Dr0 不使能」同样报错。两种做法都不成立，所以这个自测本来就无法通过。
2. **`arm=ok` 是有意义的成功。** `arm_thread` 先 `SuspendThread` 再 `SetThreadContext`，只有 API 返回 `Ok` 才写 `arm=ok`；离线复现证明同一路径在挂起的其它线程上 Dr0/Dr7 能读回、且写监视地址真的会触发断点。
3. **这次监视是否覆盖了主线程无法从报告确认。** `logic_frames=0` 只说明扫描瞬间该线程栈上没有 `GameManager.Update` / `LFEMMJADHPE.Tick` 帧，`managed_frames=12` 更像协程/工作线程；但也可能是主线程停在别处。断点在 arm 之后持续有效，所以只要 47868 确实是处理点击的线程，仍可能命中——报告证明不了这一点。点击「装备」的 UI 回调在 Unity 主线程执行，因此这次 `hits=0` 既不能证明也不能否定本地写入路径。
4. **建议停止这条线（不再盲试）。** 依据不是这一次的 `hits=0`，而是 #127 的 196 线程全量监视同样 `hits=0`：那次地址也是用「当前花 GUID 在列表中的位置」得到的（`index=3`），覆盖面包含主线程。两次合起来，本地写入假设已经得不到支持；继续试只能得到「再一个无法归因的 0」，而真正卡点（反作弊下能否安全调用、入口版本漂移）不会因此解决。若老板要求把这一点做实，最小改动见第 4 节。

## 1. `self_test` 到底失败在哪

### 1.1 实现路径

`agent/src/live/watch.rs::self_test_debug_registers`：

1. `OpenThread(THREAD_GET_CONTEXT | THREAD_SET_CONTEXT | THREAD_QUERY_INFORMATION, false, GetCurrentThreadId())`；
2. `GetThreadContext(CONTEXT_DEBUG_REGISTERS_AMD64)`，记录原始 `Dr0`、`Dr7`；
3. 把 `context.Dr0` 改成 `0x1234_5678`（`Dr7` 不变，L0=0），`SetThreadContext`；
4. 再次 `GetThreadContext`，要求 `check.Dr0 == 0x1234_5678 && check.Dr7 == original_dr7`；
5. 无论成败都写回原始 `Dr0/Dr7`。

### 1.2 离线复现（独立进程，非游戏）

用与 agent 相同的调用序列、同一个 `windows` crate 0.62.2 在测试进程里跑四种组合：

| 场景 | 调用对象 | `SetThreadContext` 结果 | 读回 |
|---|---|---|---|
| A：Dr0 写入、Dr7 不变（`self_test` 原样） | **当前线程** | 成功 | `Dr0=0`，写入被静默丢弃 |
| A2：Dr0=有效地址 + `Dr7` 使能 L0 | **当前线程** | 失败，`HRESULT(0x800703E6)`（`ERROR_NOACCESS`） | — |
| C：Dr0=有效地址、Dr7 不变 | 挂起的其它线程 | 失败，`HRESULT(0x800703E6)` | — |
| B：Dr0=监视地址 + L0/RW0/LEN0（`arm_thread` 原样） | 挂起的其它线程 | 成功 | `Dr0`/`Dr7` 一致；恢复运行后写监视地址触发 `EXCEPTION_SINGLE_STEP` |

关键输出（B）：

```text
GetThreadContext ok: dr0=0x0 dr7=0x0
SetThreadContext ok (dr0=0x7FF775988190 dr7=0x90001)
read-back dr0=0x7FF775988190 rem=0x0 dr7=0x90001
after resume: hit=true rip=0x7FF7759491EF
```

结论：

- `self_test` 在**两个层面**上都无效：目标线程是**当前正在运行的线程**（A 静默丢弃、A2 直接报 `ERROR_NOACCESS`），并且它只写 `Dr0`、没有在 `Dr7` 里使能 L0（C 直接报 `ERROR_NOACCESS`）。所以这个自测在 Windows x64 上本来就不可能通过，和句柄真假无关。
- B 是 `arm_thread` 的真实路径（挂起其它线程、同时写 Dr0 与 Dr7 的 L0/RW0/LEN0）：读回一致，且写监视地址真的触发断点。**`arm=ok` 代表断点确实装上，不只是流程走完。**

### 1.3 对本次报告的解释

- `self_test=false`：预期行为，可以忽略；它从未能证明 arm 无效。
- `arm=ok`：`SetThreadContext` 在该挂起线程上成功。结合 B 段，断点大概率已生效。
- 更可靠的自测应该是：在**目标线程挂起期间**写入后立刻 `GetThreadContext` 读回 Dr0/Dr7，并把它写进报告（当前 `arm_thread` 没有回读）。这是后续若复用代码时应补的一项，不是本次失败的原因。

## 2. 为什么没有选中逻辑线程

### 2.1 当前判据

`select_thread`：

1. 用 Toolhelp 枚举本进程除当前线程外的所有线程；
2. 逐个 `SuspendThread`，读 `RIP` 与 `RSP` 向上 256 个字（2 KiB），再 `ResumeThread`；
3. 统计落在 il2cpp 段（`0x6D2B000..0x1A3DACD0`）的地址数 `managed`；
4. 统计落在两个**具体函数范围**的地址数 `logic`：
   - `GameManager.Update`：`0xF428110..0xF42A626`
   - `LFEMMJADHPE.Tick`：`0x117BC600..0x117BCFD0`
5. 按 `logic`、`managed` 排序取第一，`logic=managed=0` 时退回最小 TID。

### 2.2 为什么是 0

- 判据依赖「线程此刻正停在 Update/Tick 里面」。Unity 主线程大部分时间在原生渲染、`Present`、垂直同步或消息等待，扫描瞬间栈上通常没有这两个函数的帧，`logic` 自然是 0。
- `managed_frames=12` 只是说这个线程栈上有 12 个 il2cpp 地址，可能是协程/任务/GC 工作线程；这不能说明它处理 UI 点击。
- 扫描发生在点按钮的时刻，而点击发生在之后（老板还要切回游戏），用「点按钮那一瞬的栈」预测「几秒后处理点击的线程」本身不可靠。
- 报告无法证明 47868 是不是主线程：它只说明该线程当时没有 Update/Tick 帧。要确定主线程，应该对 `UnityWndClass` 游戏窗口调用 `GetWindowThreadProcessId`，而不是栈采样或最小 TID。

### 2.3 点击「装备」大概率在哪个线程

- Unity 的输入分发、UI 事件、`MonoBehaviour` 回调都在**主线程**；圣遗物弹窗的「装备」按钮回调同样在主线程。
- 网络回包（`AvatarEquipChangeNotify`）即使由 socket 线程接收，写入 `AvatarData` 的提交处理通常也会被排队到主线程执行。
- 因此真正会写 `AvatarData+0x68` 的线程首先应该是主线程；本次是否覆盖它，取决于 47868 的身份，报告没有给出证据。

## 3. `hits=0` 的判断

### 3.1 这次不能作为否定证据

地址校验通过（`expected == actual`，并且是从当前花 GUID 在列表中的位置得到），arm 也大概率生效，但**无法确认 47868 覆盖了处理点击的主线程**。因此本次 `hits=0` 只能说明「线程 47868 没有写这个元素」；如果它不是处理点击的线程，就什么也说明不了。

### 3.2 但整体证据已经够了

- #127 的 22:29 全线程版本：`armed=196 arm_failed=0`，`hits=0`；那次 `index=3` 同样是「按当前花 GUID 在列表里定位下标」得到的（未回退到 0），监视地址与本次同构。它覆盖了包含主线程在内的所有线程。
- 那次的两个弱点（`self_test=false`、4 个线程恢复失败）都不影响「主线程已 arm」这一点；`self_test` 已证明与 arm 无关。
- 两次合计：一个覆盖全线程但地址未回读，一个地址回读通过但线程身份不确定。**没有任何一次同时做到「地址回读 + 确认覆盖主线程」。** 但全线程那次在地址推导上与本次等价，因此本地写入假设已经得不到支持。
- 仍无法排除的解释：反作弊在 arm 之后清掉/忽略 Dr 寄存器；点击没有真正提交（选中的花已装备、被锁定、或界面状态不对）；客户端只在收到服务器通知后重建整个列表/对象，而不是原地写这个元素。

### 3.3 建议：停止这条线

理由：

1. 继续盲试的边际信息很低：要么再得到一次无法归因的 0，要么需要先把「主线程 + 地址回读 + Dr 存活检查」都做对，才可能有一次可解释的结果。
2. 即使抓到写点，也只解决「谁写了本地列表」；真正的写入入口、线程契约、回滚和反作弊风险仍在，且入口会随版本漂移。
3. 项目约定是 `hits=0` 即停；本次虽然不是一次有效测试，但加上 #127 的全线程结果，继续投入不符合收益。
4. 若将来重启，应先满足 #127 文档列出的前提（测试账号、反作弊豁免、可调试构建），而不是再靠 Dr 盲监视。

## 4. 如果老板坚持再要一次「可解释」的测试：最小改动

只改三处，风险与上次同量级（略高）：

1. **线程改用确定来源**：找到类名 `UnityWndClass` 的游戏窗口，用 `GetWindowThreadProcessId` 取窗口线程（Unity 主线程）；不再用栈帧启发式。若还想覆盖网络提交，可再加 1 个线程（socket/网络线程），但总线程数不超过 2。
2. **arm 后回读校验**：`arm_thread` 在 `SetThreadContext` 之后立刻 `GetThreadContext`，确认 `Dr0 == watch` 且 `Dr7` 的 L0/RW0/LEN0 位正确，把结果写进报告（`arm_check=ok|mismatch`）。这一步才能把「arm 成功」变成「断点确实在」。
3. **窗口内再读一次 Dr**：窗口结束时（恢复前）再读一次目标线程的 Dr0/Dr7，若已被清零，说明有外部（反作弊）干预，报告写 `dr_cleared=true`，并把这作为停止依据。

风险变化：

- 主线程被改 Dr 的可见性可能高于工作线程；2 个线程使恢复失败的面扩大一倍（但恢复路径已在本机验证，失败会保留 VEH 并告警）。
- 仍然不改游戏内存、不发请求、不调用游戏方法；最坏情况仍是崩溃/被检测。

即便如此，这只是一次「把假设测清楚」的实验，不是通往产品实现的捷径。

## 5. 记录与后续

- 本次真机结论：地址正确、装载成功、恢复干净、线程错误、`hits=0`，**不构成对本地写入路径的否定**；结合 #127 全线程结果，建议停止。
- 自测缺陷已定位：它同时踩了两个坑——目标线程是当前运行线程，且只写 Dr0 未使能 Dr7 的 L0；以后复用 `watch-probe` 时应改成「在目标线程挂起期间写入并回读」，并核对 L0/RW0/LEN0。
- 未改任何代码、未重跑、未让老板操作；`docs/validation/issue-128-watch-operator-checklist.md` 保持原样，只追加本文链接。
