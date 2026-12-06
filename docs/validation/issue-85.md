# #85 代理穿戴执行与游戏内自动事件验证记录

验证对象：第一方游戏内代理（`genshin-go-agent`）在国服官服原神 `7.2.0` 上的逐部位穿戴执行，以及启动器核心在场景/队伍事件后下发的自动穿戴命令。

范围说明：老板已决定把真实客户端验证（管理员只读探测、真实穿戴、自动换装）统一并入 #86。本文档记录 #85 的离线实现与自动化证据；真实客户端行为不在本记录中伪造或提前勾选。离线部分由 `cargo test --locked`、`cargo clippy --locked --workspace --all-targets -- -D warnings` 与 `./scripts/check-windows.ps1` 覆盖。

## 实现范围与代理边界

- 核心下发逐部位命令：目标角色 GUID、实例 GUID、部位与期望指纹。代理每次执行前读取当前快照（实时源最多复用 250ms 缓存），逐件校验目标角色存在、实例存在、部位一致、指纹一致。
- 逐件结果：成功返回「已装备」；实例不存在返回「缺失」；指纹变化返回「指纹不符」；校验通过但客户端执行失败、角色不存在、部位不符、断管等返回「失败」并带原因。
- 空位不产生命令：启动器解析预设时把未绑定部位标记为「空位：保留原装备」，只把有实例的部位发送给代理；代理不会收到空位动作，也不会清空玩家装备。
- 隔离与不重试：单个部位失败不影响其他部位；代理不缓存、不排队、不自行重试命令。启动器断开或管道中断后，每个未完成部位返回明确失败，不伪造成功。
- 事件驱动：场景或队伍事件到达后，启动器完成条件评估、冲突检测与预设解析，再通过代理端口下发自动穿戴命令；代理只执行已解析的逐件命令，不判断预设、触发或冲突。
- 退出与卸载：启动器退出后不再有管道客户端，代理不再接收或执行命令；游戏退出时 `DllMain(DLL_PROCESS_DETACH)` 置位关闭标志，服务循环停止接受新连接。
- 真实写入入口未确认前失败关闭：首次真实穿戴只做一次只读扫描，把候选 singleton/class/method/entry 写入 `%TEMP%\genshin_go_wear_scan.txt`，随后逐件返回「失败：当前构建尚未确认穿戴入口」。不误写、不伪造服务器请求、不自行重试。

## 离线自动化覆盖

| 覆盖项 | 测试 |
|---|---|
| 命令解析：角色、实例、部位、指纹逐项校验，异常部位不触发写入 | `agent::source::tests::wear_rejects_unknown_character_and_wrong_slot_before_writing` |
| 缺失与指纹不符分支跳过并继续执行其他部位 | `agent::source::tests::wear_skips_missing_and_mismatched_slots_and_equips_the_rest` |
| 单部位真实失败只影响该部位 | `agent::source::tests::wear_reports_a_real_equip_failure_for_that_slot_only` |
| 夹具穿戴后装备归属与当前装备一致，实例从原角色转移 | `agent::source::tests::fixture_wear_persists_equipment_and_moves_instance_owner` |
| 空位保留、缺失/指纹不符与部分成功的结果合并 | `presets::tests::wear_resolution_reports_missing_mismatch_and_transfer_owner` |
| 场景事件命中后执行核心下发的自动命令，未命中不执行 | `presets::tests::scene_trigger_executes_resolved_wear_through_the_proxy_port` |
| 队伍事件命中后执行自动命令，队伍不匹配不执行 | `presets::tests::team_trigger_executes_resolved_wear_and_ignores_other_teams` |
| 启动器停止后不再评估或执行新的触发 | `presets::tests::trigger_tracker_coalesces_changes_and_stops_after_shutdown` |
| 管道断开逐件返回失败、不自行重试 | `game_proxy::pipe::tests::wear_on_a_dropped_pipe_reports_each_slot_as_failed_without_retrying` |
| 命名管道穿戴往返与装备刷新 | `game_proxy::pipe::tests::named_pipe_port_resolves_artifacts_wears_and_refreshes_equipment` |
| 未验证客户端构建或入口时失败关闭 | `agent::source::tests::live_source_fails_closed_when_the_build_is_not_verified`、`agent::live::wear::tests::wear_candidate_filter_matches_equip_and_relic_names` |
| 快照读取、事件推送与管道服务 | `agent::tests::pipe_server_reports_unverified_uid_and_serves_fixture_data`、`agent::tests::event_detection_only_reports_actual_transitions` |

## 真实客户端验证（并入 #86）

下表所有步骤都需要真实客户端与内存写入入口，本轮不执行、不观察、不勾选。执行后由 #86 用真实观察替换。

| # | 操作 | 预期 | 本轮状态 |
|---|---|---|---|
| 1 | 打开角色 A 的圣遗物界面，记录 5 个部位当前装备与实例 GUID | 代理仓库与游戏内装备一致 | 并入 #86 |
| 2 | 在启动器角色 A 详情中手动穿戴一个含 4–5 件绑定的预设 | 逐件返回「已装备」；游戏内角色 A 装备与结果一致 | 并入 #86 |
| 3 | 在角色 B 详情中把同一预设绑定实例穿戴到 B（含从 A 转移的部件） | 成功部位从 A 转移到 B；逐件结果与游戏一致 | 并入 #86 |
| 4 | 使用一个仅绑定 2 个部位、其余空位的预设穿戴 | 空位不产生命令、不改变游戏内该部位装备；结果标记「空位保留」 | 并入 #86 |
| 5 | 让一个实例指纹变化后执行穿戴 | 该部位返回「指纹不符」并跳过，其他部位继续执行 | 并入 #86 |
| 6 | 让一个绑定实例从仓库消失后执行穿戴 | 该部位返回「缺失」并跳过，其他部位继续执行 | 并入 #86 |
| 7 | 构造一个有效件 + 一个缺失/指纹不符件的部分成功预设 | 游戏内实际装备只包含成功件；逐件结果与游戏内装备逐项一致 | 并入 #86 |
| 8 | 打开自动换装总开关，配置场景条件预设；从大世界进入命中场景 | 代理收到核心下发的自动命令并执行；摘要显示完成/部分装备 | 并入 #86 |
| 9 | 配置队伍条件预设；切换队伍到命中组合 | 命中时执行自动命令；不命中时不执行 | 并入 #86 |
| 10 | 在自动换装进行中/空闲时关闭启动器 | 代理不再接收或执行新命令；游戏内不再发生自动换装 | 并入 #86 |
| 11 | 启动器异常断开后重新打开并观察 | 旧命令不会在断开后继续执行；重新连接后可继续读取/穿戴 | 并入 #86 |
| 12 | 退出游戏 | 代理随游戏进程卸载，不残留管道服务或后台线程 | 并入 #86 |

## 给 #86 的只读探测清单

真实穿戴前先确认写入入口。以下工具都已存在，只读运行，不需要在本轮执行。

| 工具 / 脚本 | 运行方式 | 输出 | #86 要确认的字段 |
|---|---|---|---|
| `scripts/probe-game-offsets.ps1` | 管理员 PowerShell：`pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1` | 默认 `%TEMP%\genshin_go_offsets_probe.json` | `peTimestamp`、`globalStatic`、`poolBase`、`singletonCount`、`singletonNames`、`modules`、`avatarCount`、`artifactCount`、`anchors`；确认 7.2.0 偏移仍有效 |
| `agent/src/live/wear.rs` 内建一次性扫描 | 经启动器正常注入后触发一次穿戴（入口未确认时自动触发；只读） | `%TEMP%\genshin_go_wear_scan.txt` | 每行 `singleton=<key> class=<class> method=<name> entry=0x<addr>` 或 `class=<class> method=<name> entry=0x<addr>`；确认装备/圣遗物相关 singleton 的类名、方法名与入口地址 |
| `examples/proxy_probe.rs` | 启动器连接后：`cargo run --example proxy_probe -- --watch-events` | 标准输出 JSON（`hello`、`status`、`characters`、`artifacts`、`equipment`、`events`） | UID/场景/队伍事件、角色与圣遗物数量、装备归属；确认事件推送与仓库一致 |
| `scripts/verify-game-live.ps1` | 管理员 PowerShell：`pwsh -NoProfile -File .\scripts\verify-game-live.ps1` | `%TEMP%\genshin_go_ro_live_verify.json` / `.txt` | `pe_timestamp`、`uid_readable`、`scene_id`、`team`、`characters`、`artifacts`、`equipment`、`fingerprint_stable`、锚点 |

写入入口需要补读的运行时目标（当前扫描只记录名称与入口地址，未读取参数与调用约定）：

- 单例：`HDAGEENEGPJ`（物品/圣遗物仓库）、`PIDAHDPFKBG`（实体）、`NGCHJLOGLKJ`（队伍）、`HBIJFOJIFAH`（玩家）、`CJJDJJNDMEP`（圣遗物实例）、`LOPOKBINJOP`（角色实体）。
- 候选类：`ReliquaryManager` 及扫描文件中命中的类；候选方法名包含 `equip`、`relic`、`wear`。
- 需确认字段：类名、方法名、方法入口地址、参数个数与类型、静态/实例方法、调用约定、是否需要主线程或游戏线程、返回值/异常语义、穿戴后仓库与装备映射的更新时机。
- 确认后在 `agent/src/live/wear.rs` 填充写入调用，仍保持逐件校验、失败隔离、断管报错与不重试；然后按上表重跑真实客户端步骤。

## 当前实现状态与结论

- 已完成：代理逐部位校验与执行框架、缺失/指纹不符跳过、单部位失败隔离、空位不动作、断管逐件失败、场景/队伍事件到核心命令再到代理执行的离线路径、启动器停止后不再触发、游戏退出停止接收。
- 未完成：真实客户端穿戴写入入口。国服 `7.2.0` 客户端受保护，非管理员无法读取进程内存；管理员只读探测与 UAC 提权不在本轮范围。#86 需要先运行上表探测、确认入口参数与线程要求，再填充 `agent/src/live/wear.rs`。
- 入口确认前代理保持失败关闭：首次真实穿戴只做一次只读扫描并逐件返回失败，不会误写、不会伪造请求、不会自行重试。
- 本轮不关闭 #85；真实客户端穿戴与自动换装验证并入 #86。

## 全量验证记录

- `./scripts/check-windows.ps1`（退出码 0）：
  - `cargo fmt --check`、零宽字符检查、协作与技能文档链接检查通过。
  - `cargo clippy --locked --workspace --all-targets -- -D warnings` 通过。
  - `cargo test --locked --lib`：347 passed / 0 failed / 6 ignored。
  - 游戏资料包投影与发布脚本离线测试、Issue 同步脚本离线测试、通用子任务发布脚本离线测试通过。
  - `nsh check`、NSH 根项目 `nsh test`：385 tests，379 passed / 0 failed / 6 skipped。
  - NSH 隔离夹具 `nsh check` 与 `nsh test`：71 tests，71 passed / 0 failed。
- `cargo test --locked -p genshin-go-agent`：24 passed / 0 failed / 1 ignored（`live_ro_verify_running_process` 需要管理员权限与运行中的游戏）。

