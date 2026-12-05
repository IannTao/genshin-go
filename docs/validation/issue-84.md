# #84 游戏内代理只读枚举实机冒烟

本记录验证第一方 `cdylib` 代理在真实客户端中加载后，启动器通过命名管道看到的角色、圣遗物仓库、当前装备、场景与队伍是否与游戏内一致，并验证 UID 可读性、场景/队伍事件、加载路径与开关约束。

> 状态：实机步骤和观察表已就绪，尚未在老板账号上执行。离线协议、夹具、事件与加载路径由 `cargo test`/NSH 检查覆盖；实机格子不得用构造数据填写。

## 前置条件

- Windows 10/11 x64，国服官服原神 `7.2.0`，游戏未启动。
- 启动器按仓库说明构建，并已运行 `./scripts/build-agent.ps1 -Release -Destination <启动器安装目录>`，确认 `<启动器安装目录>/GenshinGoAgent/GenshinGoAgent.dll` 存在。
- `plugins/GenshinGoAgent` 不是代理来源；可在 `Plugins` 下故意放一个同名目录，验证它不会被加载。
- 启动器与游戏均使用当前 Windows 用户；实机注入需要管理员权限。
- 记录 UID、服务器、角色名与数量等敏感信息时按需打码，交付评论不要贴完整 UID。

## 步骤与观察

| # | 操作 | 预期 | 实际 | 结论 |
|---|---|---|---|---|
| 1 | 打开启动器 → 插件管理，开启「启用注入」，保持「游戏内代理（圣遗物穿戴）」启用 | 内置条目显示版本与协议版本，状态不显示为版本不匹配 | 待填 | 待填 |
| 2 | 点击首页「启动游戏（已启用注入）」并在 UAC 选择「是」 | 只启动一个游戏实例；插件管理显示代理已连接（代理版本、游戏构建 7.2.0、协议版本 1） | 待填 | 待填 |
| 3 | 以管理员 PowerShell 运行 `cargo run --example proxy_probe` | 输出 `hello.uid_readable=true` 且 `uid` 与游戏内账号 UID 一致，`game_build=7.2.0` | 待填 | 待填 |
| 4 | 对比 `proxy_probe` 的 `characters` 与游戏「角色」列表 | 实例 GUID 唯一；configId、名称、等级、命座、普攻/战技/爆发等级逐项一致 | 待填 | 待填 |
| 5 | 对比 `artifacts` 与游戏圣遗物仓库 | 数量一致；套装、部位、等级、稀有度、主副词条、装备归属角色、锁定状态逐项一致；`fingerprint` 非空且重复运行稳定 | 待填 | 待填 |
| 6 | 对比 `equipment` 与角色详情当前装备 | 每个角色五个部位与游戏一致；未装备部位不出现 | 待填 | 待填 |
| 7 | 对比 `status.scene_id` 与游戏当前场景 | 场景 ID 一致；进入另一场景后 `--watch-events` 收到 `scene_changed` | 待填 | 待填 |
| 8 | 对比 `status.team` 与当前队伍 | 成员 GUID 集合与顺序符合游戏队伍；切换队伍后收到 `team_changed` | 待填 | 待填 |
| 9 | 在登录前后观察 UID | UID 未验证时 `uid_readable=false` 且 `uid=null`；验证后才收到 `uid_readable` 事件 | 待填 | 待填 |
| 10 | 关闭「游戏内代理」条目或关闭注入总开关，重启游戏 | 游戏内不存在 `GenshinGoAgent.dll` 模块；启动器状态为「代理已停用」或「注入未开启」 | 待填 | 待填 |
| 11 | 在 `Plugins/GenshinGoAgent` 放同名 DLL，保留内置条目启用，重启游戏 | 加载的是 `<启动器安装目录>/GenshinGoAgent/GenshinGoAgent.dll`，不是用户目录文件 | 待填 | 待填 |
| 12 | 用离线测试把协议版本或游戏构建改为不一致 | 启动器显示「版本不匹配」并保持只读，不崩溃；恢复后重新连接正常 | 待填 | 待填 |

## 证据采集

- 代理探针输出：`cargo run --example proxy_probe -- --watch-events > proxy-probe.json`（PowerShell 重定向即可）。
- 已加载模块（管理员 PowerShell）：
  `Get-Process YuanShen | Select-Object -ExpandProperty Modules | Where-Object ModuleName -eq 'GenshinGoAgent'`
- 版本与构建：游戏目录 `config.ini` 的 `[General] game_version`，启动器插件管理内置条目显示值。
- 事件记录：在 `proxy_probe` 输出中保留 `events` 数组，并记录触发动作与本地时间。

## 结论填写规则

- 只有真实客户端观察通过才可把「实际」「结论」填为通过。
- 任一数据项不一致时保持 #84 打开，记录差异（角色、部位、字段、期望值与实际值）并附证据文件。
- 实机未执行时不得把本记录用于勾选 #84 的实机验收项；离线测试另见 `cargo test` 与 `scripts/check-windows.ps1` 记录。
