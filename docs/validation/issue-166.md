# #166 `check-windows.ps1 -Fast` 本地快检验证记录

验证日期：2026-12-12，分支 `IannTao/166`（基线 `22c4cf0`）。目标：给 Windows 验收脚本增加开发期快检开关，把全量门禁留给本地合并前的一次运行。

## 实现摘要

- `scripts/check-windows.ps1` 新增 `-Fast`：只跑 `cargo clippy --locked --workspace --all-targets -- -D warnings` 与 `cargo test --locked --lib`，随后在 NSH 阶段前返回。
- `-Fast` 跳过 `check-static.ps1`（格式、零宽字符、架构分层、UI 规范、数据目录隔离、版本与文档链接）、资料包与脚本离线测试、NSH 根项目 `nsh check` / `nsh test`、NSH 隔离夹具。
- 启动时打印被跳过的阶段与「全量请在合并前跑」提示，避免被误当成全量。
- `-Fast` 与 `-OnlyNsh` 同给直接 `throw` 退出（退出码 1）；`-Fast` 与 `-Filter` 同给同样报错，因为 `-Filter` 只作用于被跳过的 `nsh test`。
- 默认与 `-OnlyNsh` 的步骤顺序未改：静态脚本 → Clippy → `cargo test --lib` → 三个脚本离线测试 → `nsh check` → 根 `nsh test` → 夹具 `nsh check` / `nsh test`；`-OnlyNsh` 仍从 `nsh check` 开始。
- 新增脚本头 comment-based help（`-Fast` / `-OnlyNsh` / `-Filter` 说明），`AGENTS.md` 改为「开发中默认 `-Fast`，全量只在合并前跑一次」，`README.md` 补充同一口径。

## 实测

| 场景 | 结果 |
|---|---|
| `./scripts/check-windows.ps1 -Fast`（测试目标尚未编译） | 退出码 0，5 分 09 秒（其中测试配置冷编译 4 分 45 秒） |
| `./scripts/check-windows.ps1 -Fast`（已构建缓存） | 退出码 0，23 秒；core 211 passed / 6 ignored、ui 3 passed、workbench 338 passed / 1 ignored |
| `./scripts/check-windows.ps1 -Fast -OnlyNsh` | 退出码 1，报错「参数 -Fast 与 -OnlyNsh 互斥」 |
| `./scripts/check-windows.ps1 -Fast -Filter xxx` | 退出码 1，报错「参数 -Fast 与 -Filter 不能同用」 |

## 全量验收（合并前）

2026-12-12 在 `IannTao/166`（已含最新 `main` `22c4cf0`）运行不带参数的 `./scripts/check-windows.ps1`，退出码 0，总耗时 11 分 25 秒：

| 阶段 | 结果 |
|---|---|
| `check-static.ps1` | 格式、零宽字符、架构分层、UI 规范、数据目录隔离、NSH 版本同步、应用版本与文档链接全部通过 |
| Rust Clippy | 通过（`-D warnings`） |
| `cargo test --locked --lib` | core 211 passed / 6 ignored，ui 3 passed，workbench 338 passed / 1 ignored |
| 游戏资料包、Issue 同步、子任务发布脚本离线测试 | 通过 |
| NSH 根项目 | `nsh check` 1.1 秒，`nsh test` 34 tests / 34 passed |
| NSH 隔离夹具 | `nsh check` 1.0 秒，`nsh test` 76 tests / 76 passed（含 headless runner 编译 7 分 29 秒） |

首次尝试在夹具测试 runner 冷编译阶段超过工具 40 分钟上限被终止（当时已通过静态、Clippy、Rust 测试、脚本离线与根 NSH 阶段），复跑命中编译缓存后 11 分 25 秒全绿；两轮均无测试失败。

## 未执行项与边界

- `-OnlyNsh` 未单独运行：其代码路径本次未改动，默认全量已覆盖同一 NSH 段。
- `-Fast` 不覆盖零宽字符、文档链接与 NSH 界面测试；这些由合并前的全量脚本兜住。
