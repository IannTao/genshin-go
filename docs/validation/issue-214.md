# #214 设置「以管理员身份启动」验证记录

验证目标：在设置「常规」页签提供持久的「以管理员身份启动」开关；非管理员启动时通过
Windows UAC 主动提权重启自身，保留原命令行参数与工作目录、维持单实例；拒绝或失败时
保留普通权限实例并给出结构化中文提示，不进入自动重试循环；同时明确并实现与开机自启
登录项的组合行为。

## 行为与实现

- **设置与持久化**：`settings.json` 的 `startup.launch_as_admin`（默认 `false`，缺字段
  兼容旧文件），由 `genshin_go_core::settings::StartupSettings` 单写者持久化，
  设置页沿用 `PreferencesController`（`launcher/settings/preferences.rs`）与结构化
  `Notice` / `notice_banner_with_id`。开关状态保存在用户可写的数据目录
  （`%LOCALAPPDATA%\Genshin-Go\settings.json`；测试用 `GENSHIN_GO_DATA_DIR` 隔离），
  不写入任何需要管理员权限才能修改的位置。
- **启动自动提权**：应用挂载后 `PreferencesController::mount_startup_launch` 只执行一次
  启动检查。若开关开启且当前不是管理员，则通过 `ShellExecute` 的 `runas` 动词启动同一
  可执行文件的新实例；新实例带隐藏参数 `--internal-elevated-handoff <旧进程 PID>`，
  并携带原命令行参数、原工作目录以及隔离时的 `GENSHIN_GO_DATA_DIR` 数据目录。已是
  管理员时不弹 UAC、不做重启。若本次启动来自登录项（见下），自动提权不触发。
- **单实例与交接顺序**：旧实例在 UAC 对话框打开期间保持存活；只有 Windows 成功创建
  提权进程后，旧实例才调用 `quit()` 退出。提权新实例在创建 UI 和 NSH 单实例互斥量
  之前先等待旧 PID 退出（`WaitForSingleObject`），因此不会出现两个启动器并存，也不会
  被单实例逻辑转交回旧的普通权限实例。已提权进程若仍检测到非管理员（异常情况）会由
  `HandoffLoopGuard` 记为失败状态，停止自动重试，避免重启循环。
- **设置页立即生效**：打开开关会先写入 `settings.json`，随后在当前进程不是管理员时
  立即触发一次上述提权重启；卡片同时提供「以管理员身份重启」按钮，供拒绝或失败后
  显式重试。已是管理员时显示「当前已以管理员身份运行，无需重复提权」。
- **UAC 拒绝与失败**：`ShellExecuteExW` 返回 `ERROR_CANCELLED` 时映射为
  `ElevatedRestartError::Cancelled`，当前普通权限实例保持可用，状态记为 `Declined`，
  显示中文提示「已取消管理员权限请求：本次仍以普通权限运行，不会自动重试；重新启动
  启动器或点击“以管理员身份重启”可重试。」；其他启动失败显示「无法以管理员身份重启
  启动器：…。本次仍以普通权限运行。」并记为 `Failed`。同一次运行内不会再次自动请求。
- **与开机自启的组合（登录项不提权，只手动启动提权）**：不引入 Windows 计划任务或
  任何自动绕 UAC 的持久化注册。开机自启继续使用 #161 的 HKCU `Run` 登录项，但登录项
  启动命令追加隐藏标记 `--internal-login-start`（写入、读取和卸载清理均兼容 NSH 与
  安装器按带引号可执行文件路径匹配并忽略尾随参数的既有语义）。登录启动检测到该标记时
  保持普通权限，不在登录时弹出 UAC，并在设置卡片提示「检测到开机自启启动…」；手动
  启动可执行文件时没有该标记，会按开关自动提权；登录启动后的实例仍可点击「以管理员
  身份重启」显式提权。关闭开机自启、切换设置或卸载时不需要额外的计划任务清理；卸载
  安装器与 NSH 关闭登录项都会删除该 `Run` 值。
- **与 #175 的关系**：#175 修复失败卡片里的「以管理员身份重启启动器」原本通过隐藏
  重启助手等待旧进程退出后再 `runas`。本票把 `native_environment::process` 的自重启
  `runas` 通道统一为一套：由旧实例直接 `ShellExecute runas`、新实例在启动前等待旧
  PID 退出并携带原参数/工作目录/数据目录；#175 的 `GameInstaller::restart_elevated`
  与设置开关的 `DesktopHost::restart_elevated` 共用同一实现（`restart_elevated_launcher`
  → `process::restart_elevated`）。#175 的失败提示入口与待修复任务恢复流程保持不变。
- **UAC 预期与签名状态**：项目当前发布物未做代码签名。开启开关或触发提权时 Windows
  会显示 UAC 同意提示，发布者显示为未知/未验证；接受后启动器以提升令牌运行并读取同一
  `settings.json` 与数据目录，拒绝后保留普通权限实例并记录本次拒绝。代码签名与免提示
  的绕 UAC 方案不在本票范围内（Out of scope）。

## 自动化检查

2026-12-15 合并 `origin/main`（`81cd432`）后执行 `./scripts/check-windows.ps1` 全量通过：

| 阶段 | 结果 |
|---|---|
| `check-static.ps1`（格式/零宽字符/架构分层/UI 规范/数据目录隔离/NSH 版本/应用版本/文档链接） | 全部通过 |
| Rust Clippy（`--workspace --all-targets -- -D warnings`） | 通过 |
| `cargo test --locked --lib` | core 273 passed / 7 ignored；ui 14 passed；workbench 414 passed / 3 ignored；nsh-app-genshin-go 1 passed |
| Issue 同步脚本与通用子任务发布脚本离线测试 | 通过 |
| NSH 根项目 `nsh check` / `nsh test` | 通过，35 tests / 35 passed |
| NSH 隔离夹具 `nsh check` / `nsh test` | 通过，83 tests / 83 passed |

新增/更新测试：

- `crates/core/src/settings.rs`：`launch_as_admin` 默认 `false`、缺字段兼容、`settings.json` 往返与 `startup.launch_as_admin` 键名。
- `crates/workbench/src/launcher/settings/preferences.rs`：`LaunchAsAdminState` 控制器模型单测覆盖已是管理员/不支持不请求、开机自启与交接循环保护、单飞请求、UAC 取消记为 `Declined` 且不自动重试、显式重试与失败状态提示。
- `crates/workbench/src/native_environment/process.rs`：`runas` 提权参数构造（原参数 Windows 引号转义、原工作目录、隔离数据目录参数）、引号规则与隐藏数据目录参数解析。
- `crates/workbench/src/native_environment.rs`：登录启动标记追加幂等且保留带引号路径。
- `crates/workbench/src/launcher/tests.rs`：布局交互测试覆盖开关立即请求、持久化与重开自动尝试、拒绝后不重试且可手动重试、已是管理员不弹、失败保留实例、登录启动不提权与交接循环保护。
- `tests/.fixture/App.test.tsx` / `tests/.fixture/lib.rs`：NSH 交互测试覆盖设置页开关与提示、重开自动提权一次、拒绝状态、显式「以管理员身份重启」、登录启动保持普通权限，以及已是管理员不弹提示。

## Windows 真机验证

验证日期：2026-12-15，Windows 11（本机，当前 shell 为中等完整性标准令牌）。使用本分支
`cargo build --locked -p nsh-app-genshin-go` 生成的 `target/debug/nsh-app-genshin-go.exe`，
所有运行均用隔离的 `GENSHIN_GO_DATA_DIR` 临时目录，证据目录
`C:\Users\tyc\AppData\Local\Temp\gg-acceptance\run-214\evidence\`。真实 UAC 接受与拒绝
两条路径均由操作人在系统 UAC 提示上手动确认（当前发布物未签名，UAC 显示未知发布者）。

| 路径 | 步骤 | 结果 | 证据 |
|---|---|---|---|
| 接受 UAC | 隔离数据目录预置 `startup.launch_as_admin = true`，普通权限启动启动器；UAC 提示出现后操作人点击「是」 | 旧实例退出；新实例（pid 24432，提权令牌 `TokenElevation = 1`）启动；同一时刻仅 1 个 `nsh-app-genshin-go.exe`；提权实例继续写隔离数据目录的日志（同一日志文件第 2 条「Genshin-Go 启动」，22:17:12 → 22:17:18），`settings.json` 保持 `launch_as_admin = true` | `accept-isolated-log.log`、`accept-processes.txt`、`accept-settings.json` |
| 拒绝 UAC | 隔离数据目录预置 `startup.launch_as_admin = true`，普通权限启动启动器（pid 33068）；UAC 提示出现后操作人点击「否」 | 旧实例保持存活，进程数 1，无提权新进程；隔离数据目录日志仅 1 条启动记录；通过 UI Automation 打开设置页读到提示「已取消管理员权限请求：本次仍以普通权限运行，不会自动重试；重新启动启动器或点击“以管理员身份重启”可重试。」，等待后未出现自动重试；`settings.json` 保持开关开启 | `reject-isolated-log.log`、`reject-ui-tree.txt`、`reject-settings.png` |

说明：

- 真机接受路径使用 `target/debug` 构建直接验证；其 `prepare_desktop_environment`、
  `prepare_desktop_host`、ShellExecute `runas`、单实例互斥与 `GENSHIN_GO_DATA_DIR`
  传递路径与打包产物一致。
- 本机登录项真机回归未重新执行（debug 入口不注册登录项）；登录项不提权、登录启动标记
  与手动重试组合由控制器单测、布局交互测试和 NSH 夹具交互测试覆盖，见
  `native_environment::login_marker_tests`、`startup_admin_login_launch_stays_standard_until_manual_restart`
  与 `keeps login-item starts non-elevated and allows an explicit manual restart`。
- UAC 接受后的提权实例由验证脚本结束；拒绝后的普通实例由证据收集脚本结束后清理，
  未改动真实用户数据目录。

## 边界

- 拒绝后保持开关为开启状态：下一次重新启动启动器会再次尝试一次 UAC，但在当前运行内
  不会无限自动重试；用户可关闭开关或点击「以管理员身份重启」显式重试。
- 提权 `runas` 新实例通过隐藏参数继承隔离的 `GENSHIN_GO_DATA_DIR`，在日志初始化与
  设置读取之前应用（`prepare_desktop_environment`），避免提权实例落到真实用户数据目录。
- 本票不处理代码签名、UAC 自动化点击或后台静默提权。
