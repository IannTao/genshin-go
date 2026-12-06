# #123 游戏更新后快速更新代理偏移表技能演练记录

验证日期：2026-12-06。验证对象：新增的 `game-offset-refresh` agent 技能、参数化只读偏移探针，以及国服官服原神 `7.2.0` 客户端上的演练。目标是把 #84 的定位经验固化成任意 agent 可独立执行的流程，而不是改变代理读取语义。

## 结论摘要

- 新增 [.agents/skills/game-offset-refresh/SKILL.md](../../.agents/skills/game-offset-refresh/SKILL.md)：包含触发条件、七步定位流程、两种解码算法自检、Rust 偏移同步映射、常见坑、失败诊断和老板协作话术。
- 新增 [scripts/probe-game-offsets.ps1](../../scripts/probe-game-offsets.ps1) 与 [scripts/game-offsets.profile.json](../../scripts/game-offsets.profile.json)：参数化版本、进程/PID、模块基址、PE 期望值与锚点；只用 `OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION)` 与 `ReadProcessMemory`。
- 新增 [scripts/verify-game-live.ps1](../../scripts/verify-game-live.ps1)：管理员下运行 `live_ro_verify_running_process` 的包装脚本。
- 探针离线自检通过：S-box u32/f32、SafeUInt32、SafeDouble、NativeClass 正/负句柄共 16 项全绿，校验和拒绝路径也通过。
- `cargo test --locked -p genshin-go-agent` 通过：18 passed / 0 failed / 1 ignored（ignored 项即需要管理员与运行中游戏的 live 测试）。
- **7.2.0 实机探针本轮未完成**：普通会话 `OpenProcess` 返回 Win32 错误 5；已通过 `Start-Process -Verb RunAs` 发起管理员运行，但 UAC 在 5 分钟等待窗口内未获批准，未生成新的 `genshin_go_offsets_probe.json`。因此本轮没有把 live 演练标记为通过，验收项「用 7.2.0 客户端完整演练一次，live 验证测试通过并留下记录」保持未勾选。

## 现场基线

| 项 | 值 |
|---|---|
| 客户端 | 国服官服原神 `7.2.0`（`Genshin Impact Game\config.ini`） |
| 主模块 | `YuanShen.exe` |
| PE `TimeDateStamp` | `0x6AD886FB` |
| 进程 | `YuanShen` PID `30788`（演练时仍在运行，已登录大世界）；Orca 重启后游戏 PID 变为 `22548`，普通会话再次 `OpenProcess` 仍返回错误 5 |
| profile | `scripts/game-offsets.profile.json`，版本与 PE 与 `agent/src/live/schema.rs` 一致 |
| 管理员权限 | 当前 agent 会话无管理员权限；UAC 未获批准，按约定不再重复弹 UAC |

## 交付物

| 产物 | 说明 |
|---|---|
| `.agents/skills/game-offset-refresh/SKILL.md` | 独立操作手册：触发条件、步骤、坑、失败诊断、老板话术 |
| `scripts/probe-game-offsets.ps1` | 只读探针：PE、globalStatic、pool0、单例、模块链、SafeUInt32/SafeDouble/S-box、锚点圣遗物与副词条 |
| `scripts/game-offsets.profile.json` | 7.2.0 的 RVA、全局偏移、IL2CPP 布局、模块字段与锚点 |
| `scripts/verify-game-live.ps1` | 管理员 live 测试包装 |
| `AGENTS.md` | 增加「客户端更新后代理偏移失效」技能指针 |

## 探针用法

```powershell
cd <仓库根目录>
pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1
```

常用参数：

```powershell
# 换新版本 profile，并先收集现场
pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1 `
  -ProfilePath .\scripts\game-offsets.<新版本>.json `
  -GameVersion <新版本> -ExpectedPeTimestamp 0x<新PE> -SkipPeCheck -AllowFailures

# 指定 PID 或模块基址
pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1 -ProcessId 30788
pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1 -ModuleBase 0x7FF700000000

# 不打开游戏，验证脚本自带解码实现
pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1 -SelfTest
```

退出码：`0` 关键项通过；`1` 有失败项；`3` 未找到游戏进程；`4` 打开进程被拒绝（通常不是管理员）。

## 离线自检结果

`pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1 -SelfTest`：

| 自检项 | 结果 |
|---|---|
| S-box u32（501201） | 通过 |
| S-box f32（0.0272） | 通过 |
| SafeUInt32 正向/负向密钥与校验和拒绝 | 通过 |
| SafeDouble 正向/负向密钥与校验和拒绝 | 通过 |
| NativeClass 正向负句柄（bit 63 set / bit 62 clear） | 通过 |
| NativeClass 负向负句柄（bit 63 + bit 62） | 通过 |

## 实机演练状态

| 步骤 | 状态 | 说明 |
|---|---|---|
| 确认客户端版本与 PE | 通过 | `7.2.0` / `0x6AD886FB`，与 profile、`schema.rs`、`SUPPORTED_GAME_BUILDS` 一致 |
| 只读打开进程 | **阻塞** | `OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION)` 返回 Win32 错误 5 |
| 只读探针 | **未执行** | 管理员运行已发起，UAC 在 5 分钟窗口内未批准；未生成新报告 |
| 单例/模块链/解码/锚点 | **未执行** | 依赖上一步 |
| live 验证测试 | **本轮未重跑** | 依赖上一步；#84 在 2026-12-06 11:05 对同一 PID/客户端的记录已存在，但生成于副词条修复前，不能替代本轮复验 |
| 写验证记录 | 完成 | 本文件 |

管理员命令模板（拿到权限后即可补跑）：

```powershell
cd <仓库根目录>
pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1
pwsh -NoProfile -File .\scripts\verify-game-live.ps1
```

通过标准：探针关键项全绿；`%TEMP%\genshin_go_offsets_probe.json` 中 `status=ok`；`%TEMP%\genshin_go_ro_live_verify.{json,txt}` 中 `pe_timestamp=0x6AD886FB`、`uid_readable=true`、角色/圣遗物数非零、`fingerprint_stable=true`、3 件锚点全部找到，并确认副词条在修复后已能解出。

## 与 #84 的关系

#84 已经在同一客户端（`7.2.0` / `0x6AD886FB`）上完成过真实只读枚举，记录见 [issue-84.md](issue-84.md)。本 issue 不重复实现读取逻辑，只把当时的探针与踩坑整理成可复用技能和参数化脚本；#84 的实机快照生成于副词条 `RepeatedField<u32>` 修复之前，因此本轮的 live 复验还应顺带确认副词条非空。由于管理员权限未获批准，这一步留待下一次管理员会话补跑。

## 只读与范围声明

- 探针只用 `OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION)` 与 `ReadProcessMemory`；不调用 `WriteProcessMemory`、不创建远程线程、不注入 DLL。
- 不联网、不抓包、不伪造服务器请求；不修改游戏文件或账号状态。
- 只新增技能、脚本、profile、文档与 `AGENTS.md` 指针，不改代理读取语义，不触碰 #85/#86 范围。

## 检查记录

- `pwsh -NoProfile -File scripts/check-static.ps1`：Rust 格式、零宽字符、协作与技能文档链接检查通过（文档定稿后单独复跑一次）。
- `scripts/probe-game-offsets.ps1 -SelfTest`：16 项通过。
- `cargo test --locked -p genshin-go-agent`：18 passed / 0 failed / 1 ignored。
- `./scripts/check-windows.ps1`：退出码 0。`cargo fmt --check`、零宽字符、文档链接、`cargo clippy --workspace --all-targets -- -D warnings`、Rust 单元测试 344 passed / 0 failed / 6 ignored、NSH 根项目 382 tests（376 passed / 0 failed / 6 skipped）、NSH 隔离夹具 71 passed / 0 failed 全部通过。
