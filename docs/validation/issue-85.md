# #85 代理穿戴执行与游戏内自动事件实机验证记录

验证对象：第一方游戏内代理（`genshin-go-agent`）在国服官服原神 `7.2.0` 上的逐部位穿戴执行，以及启动器核心在场景/队伍事件后下发的自动穿戴命令。离线部分由 `cargo test --locked`、`cargo clippy --locked --workspace --all-targets -- -D warnings` 与 `./scripts/check-windows.ps1` 覆盖；实机部分需在真实客户端中由人工操作，本文档只记录真实观察，不用构造数据代替结论。

## 前置条件

1. 客户端为 `7.2.0`（`config.ini` `[General] game_version = 7.2.0`，PE `TimeDateStamp = 0x6AD886FB`）。
2. 启动器版本与代理 DLL 一致，且代理位于启动器安装目录 `GenshinGoAgent\GenshinGoAgent.dll`。
3. 插件管理中「启用注入」总开关打开，内置「游戏内代理（圣遗物穿戴）」条目打开。
4. 通过启动器启动游戏并完成登录；首页代理状态为「已连接」。
5. 至少准备一个角色预设：含 4–5 个非空部位，且绑定实例均来自当前代理仓库；另准备一个空位预设用于验证空位不动作。
6. 自动换装验证使用一个 `scene_ids` 或 `team_members` 条件的预设，并打开全局自动换装开关（首次需确认风险）。

## 离线自动化覆盖

| 覆盖项 | 测试 |
|---|---|
| 命令解析：角色、实例、部位、指纹逐项校验 | `agent::source::tests::wear_skips_missing_and_mismatched_slots_and_equips_the_rest`、`wear_rejects_unknown_character_and_wrong_slot_before_writing` |
| 缺失与指纹不符分支继续执行其他部位 | 同上；`agent::tests::pipe_server_reports_unverified_uid_and_serves_fixture_data` |
| 单部位真实失败不影响其他部位 | `agent::source::tests::wear_reports_a_real_equip_failure_for_that_slot_only` |
| 夹具穿戴后装备归属与当前装备一致 | `agent::source::tests::fixture_wear_persists_equipment_and_moves_instance_owner` |
| 事件到达后执行核心下发的自动命令 | `presets::tests::scene_trigger_executes_resolved_wear_through_the_proxy_port` |
| 管道断开逐件返回失败、不自行重试 | `game_proxy::pipe::tests::wear_on_a_dropped_pipe_reports_each_slot_as_failed_without_retrying` |
| 未验证客户端构建或入口时失败关闭 | `agent::source::tests::live_source_fails_closed_when_the_build_is_not_verified`、`agent::live::wear::tests::wear_candidate_filter_matches_equip_and_relic_names` |
| 代理卸载/断开后停止接收执行 | `agent::server::request_shutdown` 的门控与 `agent` 管道测试；游戏退出由 `DllMain(DLL_PROCESS_DETACH)` 触发 |

## 实机步骤与观察表

> 状态说明：`待实测` 表示尚未在真实客户端执行；执行后用真实观察替换，不使用模拟数据。

| # | 操作 | 预期 | 实机观察 | 结论 |
|---|---|---|---|---|
| 1 | 打开角色 A 的圣遗物界面，记录 5 个部位当前装备与实例 GUID | 代理仓库与游戏内装备一致 | 待实测 | 待实测 |
| 2 | 在启动器角色 A 详情中手动穿戴一个含 4–5 件绑定的预设，确认「穿戴到本角色」 | 逐件返回「已装备」；游戏内角色 A 装备与结果一致 | 待实测 | 待实测 |
| 3 | 在角色 B 详情中把同一预设绑定实例穿戴到 B（含从 A 转移的部件） | 成功部位从 A 转移到 B；A 对应部位变空或保留非共享件；逐件结果与游戏一致 | 待实测 | 待实测 |
| 4 | 使用一个仅绑定 2 个部位、其余空位的预设穿戴 | 空位不产生命令、不改变游戏内该部位装备；结果标记「空位保留」 | 待实测 | 待实测 |
| 5 | 在预设保存后，进入游戏通过强化/替换让其中一个实例指纹变化，再执行穿戴 | 该部位返回「指纹不符」并跳过，其他部位继续执行；游戏内其他部位已换 | 待实测 | 待实测 |
| 6 | 通过合成/消耗让一个绑定实例从仓库消失，再执行穿戴 | 该部位返回「缺失」并跳过，其他部位继续执行 | 待实测 | 待实测 |
| 7 | 构造一个部分成功的预设（一个有效件 + 一个缺失/指纹不符件） | 游戏内实际装备只包含成功件；启动器逐件结果与游戏内装备逐项一致 | 待实测 | 待实测 |
| 8 | 打开自动换装总开关，配置场景条件预设；从大世界进入命中场景 | 代理收到核心下发的自动命令并执行；首页自动换装摘要显示完成/部分装备 | 待实测 | 待实测 |
| 9 | 配置队伍条件预设；切换队伍到命中组合 | 代理执行自动命令；队伍不命中时不执行 | 待实测 | 待实测 |
| 10 | 在自动换装进行中/空闲时关闭启动器 | 代理不再接收或执行新命令；游戏内不再发生自动换装 | 待实测 | 待实测 |
| 11 | 启动器异常断开（结束启动器进程）后重新打开并观察 | 旧命令不会在断开后继续执行；重新连接后可继续读取/穿戴 | 待实测 | 待实测 |
| 12 | 退出游戏 | 代理随游戏进程卸载，不残留管道服务或后台线程 | 待实测 | 待实测 |

## 实机结论

待老板按上表操作后填写。未完成实机步骤前，#85 不标记为已完成。

## 当前实现状态与阻塞

- 已完成并进入代码：代理侧逐部位命令解析与校验（角色、实例、部位、指纹）、缺失/指纹不符跳过并继续、单部位失败隔离、夹具穿戴后的装备与归属落盘、断管逐件失败、游戏退出 `DLL_PROCESS_DETACH` 停止接收、场景/队伍事件到核心自动命令再到代理执行的离线路径。
- 未完成：真实客户端的穿戴写入入口。国服 `7.2.0` 客户端受保护，非管理员无法读取进程内存；已尝试的管理员只读探测没有获得 UAC 授权，因此尚未确认客户端内部换装函数的方法名、调用约定与线程要求。`agent/src/live/wear.rs` 当前保持失败关闭：首次真实穿戴会做一次只读扫描并把候选方法写入 `%TEMP%\genshin_go_wear_scan.txt`，随后逐件返回「失败：当前构建尚未确认穿戴入口」；不会误写、不会伪造请求、不会自行重试。
- 下一步：在经启动器正常注入后触发一次穿戴，读取扫描文件中的 singleton/class/method/entry，确认参数个数与线程要求，再填充 `agent/src/live/wear.rs`。入口确认前不进行任何写入调用。
- 结论：验收项 1–4 与 7 必须在入口确认后按上表复测；在此之前不合并 main、不勾选验收项、不关闭 #85。

