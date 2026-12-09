# #86 圣遗物预设与代理穿戴实机验证记录

验证日期：2026-12-06。验证对象：国服官服原神 `7.2.0` 上的第一方游戏内代理、启动器圣遗物预设与自动换装，以及 #123 的只读偏移探针演练。本票是 epic [#76](https://github.com/IannTao/genshin-go/issues/76) 的收尾验证票。

> 结论先行：管理员只读 `verify-game-live.ps1`（PID `22548`）与 `probe-game-offsets.ps1`（PID `29920`）均已通过，并补齐了 #84 遗留的副词条复验；探针首跑暴露的 `(if ...)`、S-box 高位 Int32 与负数到无符号转换问题已一次性修复并加固，自检扩到 19 项。代理注入、预设穿戴与自动换装仍未验证：#85 的真实穿戴写入入口在源码中仍是失败关闭占位（`agent/src/live/wear.rs`），因此即使拿到管理员权限也无法在本票内完成手动穿戴与自动换装。下面逐项记录实际执行到的步骤、证据、卡点与解除条件，未验证项一律不勾选，对应 issue 保持打开。

## 现场基线

| 项 | 值 |
|---|---|
| 操作系统 | Windows 11 专业版，`10.0.26300` |
| 客户端 | 国服官服原神 `7.2.0`（`config.ini` `game_version=7.2.0`、`game_biz=hk4e_cn`） |
| 主模块 | `YuanShen.exe`，PE `TimeDateStamp=0x6AD886FB`（磁盘文件读取，与 `agent/src/live/schema.rs`、`scripts/game-offsets.profile.json` 一致） |
| 游戏进程 | 验证期间游戏重启过：verify 使用 PID `22548`，probe 使用 PID `29920`，两者均为已登录大世界 |
| 当前会话权限 | 非管理员，Medium 完整性；`OpenProcess(PROCESS_VM_READ / PROCESS_QUERY_INFORMATION)` 返回 Win32 错误 5 |
| 内置代理 | 在 `C:\` 可访问范围内未找到 `GenshinGoAgent.dll`；`target` 下无已构建启动器可执行文件 |
| 启动器数据目录 | `%LOCALAPPDATA%\Genshin-Go`（存在 `Plugins`、`settings.json` 等，无内置代理目录） |
| 代码基线 | `IannTao/86` 从 `origin/main 10618a6` 快进合并 `main 694d035`（包含 #85 与 #123 的合入） |

## 逐项实机结论

| # | 验证项（#86 任务清单） | 实际结果 | 结论 / 卡点 |
|---|---|---|---|
| 1 | 插件注入与代理握手、角色与仓库枚举（复用 #84 只读能力） | 未执行。当前 `YuanShen` 不是经启动器注入启动；本机没有打包启动器，也没有 `GenshinGoAgent/GenshinGoAgent.dll`；注入需要管理员创建挂起进程并远程加载 DLL | **未验证**：需先 `./scripts/build-agent.ps1 -Release -Destination <启动器目录>` 与可运行启动器，老板以管理员运行并在 UAC 中放行，再用启动器重新启动游戏 |
| 2 | 预设创建与编辑（#79）、手动穿戴到本角色与另一名角色（#85）、缺失与指纹不符逐件报告 | 未执行。代理未注入，界面处于只读模式（`预设只能浏览`）；且 #85 真实写入入口未实现，穿戴必然返回「当前构建尚未确认穿戴入口」 | **未验证**：依赖第 1 项；真实写入入口需另行实现 |
| 3 | 场景与队伍变化触发自动换装（#81）、共享圣遗物冲突整组放弃（#82） | 未执行。离线自动化覆盖了触发、冲突整组放弃与停止后不再触发；真实事件与真实写入未观察 | **未验证**：依赖第 1 项与真实写入入口 |
| 4 | 构建或协议不匹配时进入只读、启动器退出后停止自动执行 | 只完成离线自动化验证（`live_source_fails_closed_when_the_build_is_not_verified`、`live_reader_fails_closed_on_mismatched_pe_timestamp`、`trigger_tracker_coalesces_changes_and_stops_after_shutdown`、`wear_on_a_dropped_pipe_reports_each_slot_as_failed_without_retrying`）；真实客户端未注入，无法观察界面状态与退出行为 | **未验证（实机）**：离线路径通过，实机依赖第 1 项 |
| 5 | #123 演练：管理员 `probe-game-offsets.ps1` 与 `verify-game-live.ps1` | 两条命令均通过。verify：`status=ok`、PE `0x6AD886FB`、UID 可读、91 角色、2,484 圣遗物、`fingerprint_stable=true`，3 件锚点副词条非空且与参考值一致。probe：`status=ok`、45 项检查 0 失败、`uid=249917230`、`sceneId=3`、`teamCount=4`、91 角色、2,484 圣遗物、3 件锚点 `subStats` 非空 | **通过**：#84 副词条缺口与 #123 第 3 项均已完成 |
| 6 | #85 剩余实机项：真实换装入口确认与手动穿戴、自动换装真实生效 | 未执行；源码层面入口仍为失败关闭占位，不是「已实现待验证」 | **未验证且当前不可完成**：需要先实现并通过反汇编确认真实穿戴入口 |

## #123 管理员演练与 #84 副词条复验

### 管理员 live 验证（2026-12-06 14:11，PID `22548`）

`%TEMP%\genshin_go_ro_live_verify.json` / `.txt`：

| 字段 | 实测 |
|---|---|
| `status` | `ok` |
| `pe_timestamp` | `0x6AD886FB` |
| `uid` / `uid_readable` | `249917230` / `true` |
| `scene_id` | `3`（大世界） |
| 当前队伍 | 4 人：Linette、Mizuki、Zhongli、Linnea |
| `characters_count` | `91` |
| `artifacts_count` | `2,484` |
| `equipped_artifacts_count` / `equipment_characters_count` | `378` / `91` |
| `locked_artifacts_count` | `2,306` |
| `fingerprint_stable` | `true`（连续两次扫描） |
| 副词条 | 2,484 / 2,484 件 `sub_stats` 非空 |

3 件锚点全部命中，副词条与 2026-11-22 GGScanner 参考逐值一致：

| GUID | 套装 / 部位 | 等级 | 主词条 | 实测副词条 | 装备归属 |
|---|---|---|---|---|---|
| `0xEE56F2E00143B12` | 15038 / Flower | +20 | `hp` | `critDMG_:20.2%`、`atk_:4.1%`、`critRate_:10.1%`、`def:23` | Mavuika |
| `0xEE56F2E001CB442` | 15046 / Flower | +16 | `hp` | `critDMG_:16.3%`、`hp_:4.1%`、`critRate_:5.8%`、`atk:33` | 荧 |
| `0xEE56F2E001973E0` | 15038 / Plume | +20 | `atk` | `eleMas:19`、`def:19`、`critDMG_:34.2%`、`critRate_:6.2%` | Mavuika |

这补齐了 [issue-84.md](issue-84.md) 中「副词条尚未在实机快照复验」的缺口。

### 探针实机运行与两处脚本缺陷

探针第一次实机运行只完成「YuanShen.exe 基址」（`0x7FF709B40000`）就失败：

```text
无法将 "if" 识别为 cmdlet、函数、脚本文件或可运行程序的名称。
```

根因：PE 检查两处把 `if` 直接写在参数位置 `(if (...) {...} else {...})`，PowerShell 会把它当作命令名而不是表达式。已改为子表达式 `$(if (...) {...} else {...})`。

第二次运行前进到 28 项后在物品/词条表阶段失败：

```text
无法将值 "-1007026176" 转换为类型 "System.UInt32"。
```

根因：`Decode-SboxU32` 用 `[int]255 -shl 24` 组装高位字节，PowerShell 的 Int32 移位会把最高位置 1 的结果变成负数，随后 `[uint32]` 转换抛错。已改为按 `uint64` 移位；随后按协调者要求一次性加固所有 u32/u64 负数转换（`ConvertTo-U32` / `ConvertTo-U64` 按 `0xFFFFFFFF` 位截断），SafeUInt32 解出的 configId/skillId、物品与词条表取值、锚点 JSON 数值都改走无符号转换。自检新增 S-box 高位、u32 负值截断、u64 负值截断三个样例，从 16 项扩到 19 项并全绿。

第三次运行在 S-box 修复后通过（游戏在两次运行之间重启，PID 变为 `29920`，45 项检查 0 失败）。随后完成全量负数转换加固，第四次运行在 14:23 再次通过，结果与第三次一致：

| 字段 | 实测 |
|---|---|
| `status` | `ok` |
| `version` / `processId` | `7.2.0` / `29920` |
| `peTimestamp` | `0x6AD886FB` |
| `uid` / `uidModule` | `249917230` / `249917230` |
| `sceneId` | `3` |
| `teamCount` / `ownedAvatarCount` / `avatarCount` | `4` / `91` / `91` |
| `itemCount` / `artifactCount` | `5,219` / `2,484` |
| `singletonCount` / `textMapDelegateClass` | `259` / `Func\`2` |
| `checks` | 45 项，critical 失败 0，advisory 失败 0 |
| 3 件锚点 | 全部命中，`cfgPath=native`，`subStats` 与参考一致 |

### 非管理员尝试

```powershell
pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1 -SelfTest   # 19/19 通过，status=ok
pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1              # 退出码 4
pwsh -NoProfile -File .\scripts\verify-game-live.ps1                # 退出码 1
```

- 探针非管理员运行：`无法以只读方式打开进程 22548（Win32 错误 5）。请在管理员 PowerShell 中重新运行。`（退出码 4）
- live 验证包装：`请在管理员 PowerShell 中运行：只读打开游戏进程需要管理员权限。`（退出码 1）
- 探针自检报告：`status=ok`，19 项全部通过（S-box u32/f32/高位、u32/u64 负值截断、SafeUInt32 正向与校验和拒绝、SafeDouble 正向与校验和拒绝、NativeClass 正/负句柄）。

### 管理员复验对照表

| 字段 | 期望 | 本轮实测 |
|---|---|---|
| probe `status` | `ok` | `ok` |
| probe `peTimestamp` | `0x6AD886FB` | `0x6AD886FB` |
| probe `uid` / `uidModule` | 非零且一致 | `249917230` / `249917230` |
| probe `sceneId` | 大世界（#84 参考值 3） | `3` |
| probe `teamCount` | 4（#84 参考值） | `4` |
| probe `ownedAvatarCount` / `avatarCount` | 非零（#84 参考 91） | `91` / `91` |
| probe `artifactCount` | 非零（#84 参考 2,484，允许正常增减） | `2,484` |
| probe `anchors` | 3 件全部命中，`subStats` 非空 | 3/3 命中，`subStats` 非空且与参考一致 |
| probe `checks` | 无 critical 失败 | 45 项，critical 0，advisory 0 |
| verify `pe_timestamp` | `0x6AD886FB` | `0x6AD886FB` |
| verify `uid_readable` | `true` | `true`（`249917230`） |
| verify `characters_count` / `artifacts_count` | 非零 | `91` / `2,484` |
| verify `fingerprint_stable` | `true` | `true` |
| verify 锚点 `sub_stats` | 非空 | 3/3 非空且与参考一致 |
| verify `equipment` | 与仓库 `equipped_by` 一致 | 378 件带归属，91 名角色有装备映射 |

## #85 真实穿戴入口状态

`agent/src/live/wear.rs` 的 `equip` 目前是明确的失败关闭占位：

```rust
SCAN.call_once(|| { ... });
Err(format!(
    "当前构建尚未确认穿戴入口，代理保持只读；只读扫描结果已写入 {}",
    scan_path().display()
))
```

- 首次穿戴只会做一次只读扫描并把候选方法写入 `%TEMP%\genshin_go_wear_scan.txt`，随后逐件返回失败；它不会调用客户端换装例程。
- 因此「手动穿戴到本角色与另一名角色成功」「部分成功时游戏内装备与结果一致」「场景/队伍自动换装真实生效」在源码层面都不成立，不是本轮环境问题。
- 代理侧逐件校验、缺失/指纹不符跳过、单部位失败隔离、空位不动作、断管逐件失败、停止后不再触发等框架已由离线测试覆盖；真实写入仍是未完成项，需要单独的入口定位与调用实现（`ReliquaryManager` 候选类、方法签名、调用约定、线程要求、服务器请求语义）。
- 协调者已确认：真实换装入口另开一张票处理，不在本票内实现或伪造；因此本票不勾选 #85 的手动穿戴、自动换装实机项，也不关闭 #85。

## 解除注入卡点后的实机步骤（待执行）

以下步骤供拿到管理员权限与启动器构建后直接照做；在当前失败关闭状态下，第 4 步起会返回「当前构建尚未确认穿戴入口」，属于预期结果，不应记为穿戴成功。

1. `./scripts/build-agent.ps1 -Release -Destination <启动器安装目录>`，确认 `<启动器目录>/GenshinGoAgent/GenshinGoAgent.dll` 存在。
2. 老板退出当前游戏，运行启动器，在「插件管理」启用注入总开关与「游戏内代理（圣遗物穿戴）」内置条目。
3. 点击「启动游戏（已启用注入）」并在 UAC 中放行；进入大世界后，启动器应显示代理已连接、`7.2.0` 构建与协议版本。
4. 用 `cargo run --example proxy_probe` 或启动器页面核对角色、仓库、当前装备与 UID/场景/队伍事件。
5. 在「角色资料 → 已拥有角色 → 角色详情」新建预设，绑定 4–5 件实例，保存并重新打开确认持久化。
6. 依次验证手动穿戴到本角色、穿戴到另一名角色、空位保留、缺失实例、指纹不符与部分成功；在游戏内逐件核对实际装备。
7. 首页开启全局自动换装并完成风险确认；配置场景条件与队伍条件，分别触发并观察首页「最近自动换装」结果。
8. 构造两个共享同一实例的预设，确认整组放弃并显示冲突双方。
9. 关闭启动器，确认游戏继续保持运行时代理不再执行新的自动命令；重新打开启动器确认可继续读取。
10. 退出游戏，确认代理随进程卸载，没有残留管道。

## 与父规格 #76 验收行为的逐项对照

| #76 验收组（Testing Decisions） | 离线自动化 | 实机观察 | 综合结论 |
|---|---|---|---|
| 新建预设：仓库逐件挑选、当前装备填入、混合空位、至少一件、重名、同实例重复、重开与 UID 隔离 | 通过（`presets_round_trip_and_stay_visible_after_reopening`、`presets_are_isolated_by_uid_and_character` 等） | 未执行 | 离线通过，实机未验证 |
| 编辑与删除：替换、清空为空位、缺失实例保留/替换、删除确认、删除 UID 历史级联 | 通过（`editing_renames_and_replaces_slots_without_touching_other_uids`、`deleting_one_uid_history_cascades_its_presets_and_auto_wear`） | 未执行 | 离线通过，实机未验证 |
| 手动穿戴：本角色/其他角色、空位保留、缺失、指纹不符、部分成功、全部失败、结果持久化、UID 不一致与版本不匹配禁用 | 通过（`wear_resolution_reports_missing_mismatch_and_transfer_owner`、`wear_skips_missing_and_mismatched_slots_and_equips_the_rest`、`preset_wear_entry_disables_with_uid_proxy_and_target_reasons` 等） | 未执行；真实写入入口未实现 | 仅框架与禁用逻辑离线通过，实机写入未完成 |
| 自动配置：全局/单预设开关、风险确认、离线可关不可开、场景去重、队伍顺序无关、未配置不限制 | 通过（`global_auto_wear_persists_per_data_dir_and_survives_uid_history_delete` 等） | 未执行 | 离线通过，实机未验证 |
| 自动触发：UID 首次可读、场景/队伍变化、连续合并、相同签名不重复、退出后停止、实际 UID 优先 | 通过（`scene_trigger_executes_resolved_wear_through_the_proxy_port`、`team_trigger_executes_resolved_wear_and_ignores_other_teams`、`trigger_tracker_coalesces_changes_and_stops_after_shutdown`） | 未执行 | 离线通过，实机未验证 |
| 冲突与部分结果：共享实例整组放弃、同角色多预设整组放弃、不阻止无冲突预设、缺失实例参与判断 | 通过（`automatic_wear_conflict_detection_covers_shared_same_character_and_clean_groups`、`automatic_wear_conflict_summary_lists_both_presets_and_shared_count`） | 未执行 | 离线通过，实机未验证 |
| 离线与插件管理：四种代理状态提示与禁用、内置条目版本/不可卸载/可停用/停用不加载 | 通过（NSH 插件管理与 `game_proxy` 测试） | 未执行 | 离线通过，实机未验证 |
| 协议模块：请求响应编解码、握手缺失字段、协议/构建不匹配、畸形帧、断管失败 | 通过（`game_proxy::protocol::tests`、`game_proxy::pipe::tests`、`agent` 单元测试） | 未执行 | 离线通过，实机未验证 |
| 格式、Clippy、NSH 检查与根组件交互测试 + 实机验证真实注入/枚举/穿戴/触发/部分失败/退出停止 | 通过（见全量检查） | 未执行 | **未完成**：实机部分全部待补 |

结论：#76 的离线行为已由自动化覆盖；实机验收组仍未完成，不能据此关闭 #86 或 #85。

## 离线与回归证据

| 检查 | 结果 |
|---|---|
| `cargo test --locked -p genshin-go-agent` | 24 passed / 0 failed / 1 ignored（ignored 为需要管理员与运行中游戏的 `live_ro_verify_running_process`） |
| `cargo test --locked -p genshin-go-proxy-protocol` | 通过（该 crate 无单元测试，协议测试在根 crate `game_proxy::protocol::tests`） |
| `pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1 -SelfTest` | 16/16 通过 |
| `./scripts/check-windows.ps1` | 见下节 |
| 九页/十入口导航、插件管理、角色资料、内置抓包同步 | 由全量检查中的 NSH 根项目与隔离夹具测试覆盖，未发现行为退化；详见 `App.test.tsx` 的 `navigates the ten workbench pages from the sidebar`、插件与抓包相关用例 |

## 全量检查

`./scripts/check-windows.ps1` 完成，退出码 0：

| 阶段 | 结果 |
|---|---|
| `cargo fmt --check`、零宽字符检查、协作与技能文档链接检查 | 通过 |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | 通过 |
| `cargo test --locked --lib` | 347 passed / 0 failed / 6 ignored |
| 游戏资料包投影与发布脚本离线测试 | 通过 |
| Issue 同步脚本离线测试、通用子任务发布脚本离线测试 | 通过 |
| `nsh check` | 通过 |
| NSH 根项目 `nsh test` | 385 tests：379 passed / 0 failed / 6 skipped |
| NSH 隔离夹具 `nsh check` | 通过 |
| NSH 隔离夹具 `nsh test` | 71 tests：71 passed / 0 failed |

探针脚本修复后复跑 `scripts/check-static.ps1` 与 `probe-game-offsets.ps1 -SelfTest`（19/19）均通过；本轮只改了 PowerShell 探针与验证文档，未触及 Rust、TSX 或 NSH 代码，上面的全量结果仍然适用。

回归覆盖：`navigates the ten workbench pages from the sidebar`（十入口导航）、`confirms plugin injection, opens folder, discovers plugins, persists toggles, and deletes plugins` 与 `edits plugin settings inline ...`（插件管理）、`keeps the active profile tab and refreshes data when switching between 9- and 10-digit UIDs`（角色资料）、`capture.test.ts` 全组（内置抓包同步，含完整登录四类落库、失败与取消保留）。未发现行为退化。

## 未验证项与需要的前提

1. **#123 演练**：已完成。`verify-game-live.ps1` 与修复后的 `probe-game-offsets.ps1` 均在 7.2.0 客户端通过，记录见上；脚本缺陷修复与自检用例随本票提交。
2. **代理注入与握手**：需要可运行启动器 + 安装目录下的 `GenshinGoAgent/GenshinGoAgent.dll` + 管理员提权 + 退出当前游戏后由启动器重新启动。本机目前三者都不具备。
3. **真实穿戴与自动换装**：除上述注入条件外，还缺 `agent/src/live/wear.rs` 的真实写入入口实现。该实现需要在 7.2.0 客户端上确认换装入口的方法签名、调用约定、线程与服务器请求语义；本轮未做任何内存写入或注入。
4. **#84 副词条缺口**：已由 PID `22548` 的新快照补齐，不再列为未验证项；旧 PID `30788` 快照仅作历史参考。

## 只读与范围声明

- 本轮未调用 `WriteProcessMemory`、未创建远程线程、未注入 DLL、未修改游戏文件或账号状态。
- 未运行任何需要 UAC 的命令；未自行弹出提权提示。
- 所有实机数据引用均注明生成时间与 PID；未用构造数据或旧夹具结果代替实机结论。
