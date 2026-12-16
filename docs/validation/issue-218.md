# #218 `check-windows.ps1 -ParallelNsh` 并行 NSH 门禁验证记录

验证日期：2026-12-16，分支 `IannTao/218`（基线 `02fdf26`）。目标：给 Windows 验收脚本增加可选开关 `-ParallelNsh`，在未传 `-Filter` 时用两个独立子进程并行运行「NSH 根项目 `nsh check` / `nsh test`」与「NSH 隔离夹具 `nsh check` / `nsh test`」，默认保持串行不变。

## 实现摘要

- `scripts/check-windows.ps1` 新增可选 `[switch]$ParallelNsh`（默认串行）；新增内部参数 `-NshWorker Root|Fixture` 作为两个并行子进程的单段入口。
- 并行模式下父进程只负责启动回环 HTTP 夹具与汇总，不改动自身 `$env:`：两个子进程各自通过独立 `ProcessStartInfo` 设置工作目录（仓库根 / `tests/.fixture`）、环境变量、`APPDATA` 隔离临时目录与 stdout/stderr 日志文件；根段保留临时 `GENSHIN_GO_DATA_DIR`、回环资料包/更新 URL、插件目录、游戏数据表、抓包夹具、更新 noop 等原有 env，夹具段保留自己的四项 env。
- 两段结束后统一回放各自 stdout/stderr 日志、判定退出码并汇总失败阶段；任一失败时另一段仍正常收尾，随后清理子进程树、临时数据目录、临时 `APPDATA` 目录、日志目录与回环 HTTP 服务。
- 默认串行路径的两段也分别使用独立临时 `APPDATA` 目录并在结束后清理，避免 NSH 运行器日志/宿主数据落到真实 `%APPDATA%\com.example.genshingo`。
- `-Fast` 跳过全部 NSH 阶段并提示 `-ParallelNsh` 不生效；`-Filter` 仍只运行根项目 `nsh test`、跳过隔离夹具且不启用并行（若同时传 `-ParallelNsh` 会打印提示后按串行执行）。
- 脚本帮助、`README.md` 与 `AGENTS.md` 补充开关说明与限制；`scripts/check-static.ps1` 增加 `APPDATA` 隔离正向守卫。

## 离线夹具自测（伪 `nsh`，验证编排/隔离/失败清理）

用临时目录中的伪 `nsh.cmd` 前置到 `PATH` 运行 `-OnlyNsh` 相关路径，记录每次调用的 cwd、环境变量与时间戳，不编译真实工程：

| 场景 | 结果 |
|---|---|
| `-OnlyNsh -ParallelNsh` 成功 | 退出码 0；根段与夹具段日志文件互不相同且都回放；根段临时 `GENSHIN_GO_DATA_DIR`/回环 URL/插件/数据表/抓包/更新 noop 与夹具段四项 env 各自正确；两段 `APPDATA` 分别为不同临时目录且不在真实 `%APPDATA%` 下；两段启动时间重叠；临时目录无新增残留 |
| `-OnlyNsh -ParallelNsh` 夹具 `nsh test` 退出码 7 | 脚本退出码非 0；根段仍完成 `nsh test`（退出码 0）；日志分别回放两段 stdout/stderr 并汇总「NSH 隔离夹具（退出码 7）」；无临时目录残留，真实 `%APPDATA%\com.example.genshingo` 前后一致 |
| `-OnlyNsh -ParallelNsh -Filter "foo bar"` | 打印不并行提示；只执行根项目 `nsh check` 与 `nsh test App.test.tsx --filter ...`，夹具段未执行；退出码 0，无残留 |
| `-OnlyNsh`（默认串行） | 依次运行根段与夹具段；两段各自使用不同临时 `APPDATA` 并清理；退出码 0，无残留 |

## 真实工程实测

测试环境：同一工作区热缓存（`target/` 与 `tests/.fixture/target/` 已由首次并行运行构建），2026-12-16 至 2026-12-17 在 `IannTao/218`（基线 `02fdf26`）上实测。每次均核对两段测试计数与退出码，并确认结束后无 `cargo`/`nsh`/`rustc` 残留进程、无 `genshin-go-check*` 临时目录残留。

| 场景 | 结果 | 次数与耗时 |
|---|---|---|
| `-OnlyNsh -ParallelNsh` 冷编译 | 退出码 0；根 36/36、夹具 86/86 | 1 次：1246.7 秒（20 分 47 秒） |
| `-OnlyNsh` 串行（热缓存，安静窗口） | 全部退出码 0；根 36/36、夹具 86/86 | 2 次：162.7、148.7 秒，平均 155.7 秒 |
| `-OnlyNsh -ParallelNsh`（热缓存，安静窗口） | 全部退出码 0；根 36/36、夹具 86/86；两段并行重叠 | 4 次：103.9、104.0、107.4、106.5 秒，平均 105.5 秒；较同窗口串行缩短约 32% |
| `-OnlyNsh` 串行（更早热缓存批次） | 全部退出码 0；根 36/36、夹具 86/86 | 4 次：123.2、130.4、129.0、138.4 秒，平均 130.3 秒 |
| `-OnlyNsh -ParallelNsh`（更早热缓存批次，受外部重负载干扰） | 3 次退出码 0；1 次夹具退出码 1（`commits renewed credentials after a successful write` 耗时 14.1 秒失败）；均无临时目录/进程残留 | 例如 81.9、102.6、108.8、118.3、142.1 秒；失败时另一段根项目仍完成 36/36 |
| 夹具失败用例单独复跑（`nsh test App.test.tsx --filter "edits plugin settings inline"`） | 20/20 通过 | 0 次失败 |

说明：更早批次中另观察到 1 次夹具 `edits plugin settings inline ...` 输入少最后一字（一次 `-OnlyNsh -ParallelNsh` 在外部负载期间失败，耗时 100.7 秒；此后安静窗口并行 4/4 与串行 6/6 均未复现，该用例单跑 20/20 通过），属于脱离本并行隔离设计的既有 UI 时序偶发，根段/夹具段的文件、环境、`APPDATA` 与端口均无共享冲突证据；另一次失败与工作区 #219 默认全量冷编译（cargo/rustc 占用 CPU）时间重叠。建议合并后在安静窗口运行全量门禁复核。

## 全量验收（合并前）

2026-12-17 合并 `origin/main`（`16c3ce3`）到 `IannTao/218`（合并提交 `6f3e4c7`）后，在安静窗口运行默认路径 `./scripts/check-windows.ps1`（不带 `-ParallelNsh`，保持串行），退出码 0，总耗时 559.4 秒（约 9 分 19 秒；本工作区已有热缓存）：

| 阶段 | 结果 |
|---|---|
| `check-static.ps1` | 格式、零宽字符、架构分层、UI 规范、数据目录隔离、NSH 版本与 MCP 配置、应用版本一致性、协作与技能文档链接全部通过 |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | 通过 |
| `cargo test --locked --lib` | core 273 passed / 7 ignored，ui 14 passed，workbench 438 passed / 3 ignored，desktop 2 passed；均 0 failed |
| 脚本离线测试 | Issue 同步、通用子任务发布、开发隔离启动脚本自测全部通过 |
| NSH 根项目 `nsh check` / `nsh test` | 通过；`36 tests: 36 passed, 0 failed` |
| NSH 隔离夹具 `nsh check` / `nsh test` | 通过；`86 tests: 86 passed, 0 failed` |

全量结束后无 `genshin-go-check*` 临时目录与本次启动的 `cargo`/`nsh`/`rustc` 子进程残留。
