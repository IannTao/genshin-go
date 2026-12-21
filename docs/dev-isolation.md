# 开发/测试实例隔离（worktree 构建不干扰真实用户实例）

本文说明 worktree 构建与真实安装版 Genshin-Go 在同一台机器上并行运行时的隔离方案、worker 启动方式、仍然共享的路径与注意事项。目标来源见 Issue [#215](https://github.com/IannTao/genshin-go/issues/215)。

## 原则

- **真实用户实例保持原样**：默认数据目录（`%LOCALAPPDATA%\Genshin-Go`）仍只允许一个实例；第二个启动唤回并聚焦已有窗口；`nsh.json` 与应用 id (`com.example.genshingo`) 的更新/安装身份不变。
- **单实例作用域绑定解析后的数据目录**：`GENSHIN_GO_DATA_DIR` 决定实际数据目录；不同的解析后数据目录是两个独立作用域，可同时运行互不顶掉。
- **worker 一律走隔离脚本**：worktree 构建只能通过 `./scripts/dev-launch.ps1` 启动，该脚本自动使用临时隔离数据目录，不触碰真实用户数据与登录项。
- **默认不自动写用户文件**：隔离模式下登录项、应用内更新安装/回滚/更新助手明确拒绝执行；其余可写路径都位于隔离数据目录内。

## 原理

### 数据目录解析

`AppDataDir::resolve_default()`（`crates/core/src/local_db/files.rs`）按以下顺序解析：

1. `GENSHIN_GO_DATA_DIR`（必须是绝对路径）——隔离/显式数据目录；
2. `%LOCALAPPDATA%\Genshin-Go`——真实用户默认数据目录。

设置、`launcher.sqlite3`、`Plugins/`、`logs/`、`updates/`、资料库与图片缓存、游戏安装/更新/校验/预下载日志、备份导出目录等全部由该根目录派生。

### 单实例锁按数据目录哈希

NSH 的 `singleInstance` 互斥量按应用 id 命名，无法区分不同数据目录，所以本仓库关闭了 NSH 的该能力（`nsh.json` 的 `"singleInstance": false`；仓库不再保留独立 Rust `main.rs` 入口，统一由 `apps/desktop/src/lib.rs` 的 NSH 原生模块与宿主回调启动），改由 `crates/workbench/src/instance.rs` 自己实现：

- 将解析后的数据目录规范化（去 `\\?\` 前缀、统一斜杠、去尾部分隔符、小写）后取 SHA-256 前 16 字节作为键；
- 在 UI 启动前获取：`apps/desktop/src/lib.rs` 的 `#[native_module]` 注册入口在 `prepare_desktop_host`（含提权交接等待）之后准备运行时；NSH 生成的宿主/打包运行器通过 `#[native_components(windows)]` 回调在创建首个窗口前调用 `prepare_desktop_startup`（`nsh check` 的描述程序只调用 `native` 注册模块，不触发启动守卫或实例锁）。互斥量 `Local\Genshin-Go-Instance-<key>` 的句柄保持到进程结束；进程退出或崩溃后由系统自动释放；
- 第一个实例在 `launcher` 挂载主窗口时给标题为 `Genshin-Go` 的主窗口设置同名窗口属性 `Genshin-Go-Instance-<key>`；
- 同一数据目录的后续启动发现互斥量已存在，不会打开新窗口：它在最多 5 秒内查找带同一属性的窗口，恢复/显示并调用 `SetForegroundWindow`，随后以退出码 0 结束；即使第一实例最小化到托盘也会唤回；
- 不同数据目录得到不同互斥量与窗口属性，因此可同时运行且不会误聚焦或顶掉另一个目录的实例；
- 默认数据目录（未设置 `GENSHIN_GO_DATA_DIR`）使用同样的锁路径，只是键来自 `%LOCALAPPDATA%\Genshin-Go`，因此真实用户的单实例行为不变；
- “以管理员身份重启”的提权交接仍先等待旧进程退出释放锁，再由新进程获取同一数据目录的锁（#214 的交接顺序不变）。

### 开发构建防误触

- **调试构建拒绝默认数据目录**：`debug_assertions` 开启的构建在 `prepare_desktop_guard`（日志初始化与 UI 之前；NSH 宿主在创建首个窗口前）检查 `GENSHIN_GO_DATA_DIR`；未设置时向 stderr 输出原因并以退出码 2 退出，不会读写真实数据目录。因此 `cargo run`、`nsh run` 也必须通过 `dev-launch.ps1` 或显式设置隔离 `GENSHIN_GO_DATA_DIR`。
- **发布构建**（真实安装版/便携版）在默认数据目录下行为不变；通过 `dev-launch.ps1` 启动 worktree 打包产物时仍使用隔离目录。
- **登录项隔离**：`GENSHIN_GO_DATA_DIR` 存在时 `NativeDesktopHost::login_item` 返回 `Unavailable`，`set_login_item` 明确拒绝，写入登录启动标记 `mark_login_item_start` 也会跳过；即使运行的是带 `nsh/app.json` 的 worktree 打包副本，也不会改真实用户的 `HKCU\...\Run` 值。
- **应用内更新隔离**：
  - 更新检查与下载仍可用，但全部写入隔离目录的 `updates/`；
  - `AppUpdateService::install_downloaded` / `rollback` 在隔离数据目录下返回 `UnsupportedInstall` 并拒绝写入回滚包或替换程序目录；
  - 隐藏助手 `--internal-update-apply` 在隔离数据目录下直接失败，不清理/替换安装目录；启动清理也不会触碰当前安装目录的 `.nsh-updater-*` 残留。

## Worker / 开发者如何使用

```powershell
# 默认：创建临时隔离数据目录并启动当前 worktree 的 debug 构建
./scripts/dev-launch.ps1

# 需要保留/复用同一个隔离数据目录（例如观察重启持久化）
./scripts/dev-launch.ps1 -DataDir "$env:TEMP\gg-dev-mine"

# 启动前强制重新 cargo build --locked -p nsh-app-genshin-go
./scripts/dev-launch.ps1 -Build

# 只检查将使用的数据目录/可执行文件，不构建不启动不建目录
./scripts/dev-launch.ps1 -DryRun
```

脚本行为：

- 默认目标为当前 worktree 的 TSX 应用入口 `App.tsx`，通过 `nsh run App.tsx` 启动（自动构建 Rust 扩展）；指定 `-Executable` 时启动对应 worktree 打包副本或开发可执行文件；
- 默认在 `%TEMP%` 下新建 `genshin-go-dev-<guid>` 并保留到调用者自行清理，启动后打印进程 PID 与数据目录；
- 为子进程设置 `GENSHIN_GO_DATA_DIR=<DataDir>` 与 `APPDATA=<DataDir>\roaming`（后者用于隔离 NSH 运行器自身的支持目录/日志，如 `%APPDATA%\com.example.genshingo\logs`），启动后恢复调用方环境变量；
- 拒绝 `-DataDir` 等于或位于真实用户数据目录 `%LOCALAPPDATA%\Genshin-Go` 之下，也拒绝启动 `%LOCALAPPDATA%\Programs\Genshin-Go` 下的已安装正式版；
- `-Executable` 用于启动 worktree 打包副本等其它构建；仍受上述真实数据目录/安装目录拒绝规则约束；`-Build` 只适用于默认 TSX 入口（执行 `nsh build App.tsx`）；
- `-NoBuild` 仅配合 `-Executable` 使用，要求可执行文件已存在；`-Wait` 等待应用退出；两者可配合 CI/脚本测试。

**禁止事项（worker 约定）**：

- 禁止直接双击 `Genshin-Go.exe`、直接 `cargo run` / `nsh run`、或以默认数据目录（不设置 `GENSHIN_GO_DATA_DIR`）运行任何 worktree 构建；
- 不要把 `GENSHIN_GO_DATA_DIR` 指向真实 `%LOCALAPPDATA%\Genshin-Go` 或其子目录；
- 不要启动真实游戏、不要对真实游戏目录执行安装/更新/修复/预下载，也不要运行真实的安装器/卸载器；
- 运行测试继续使用 `scripts/check-windows.ps1` 等已有隔离夹具；不要为绕过隔离而修改 `nsh/app.json` 的 `id` 或重新打开 NSH `singleInstance`。

相关约定已同步到根 `AGENTS.md`、`README.md` 与 `docs/agents/issue-tracker.md`。

## 隔离范围与检查清单

| 项目 | 隔离方式 | 确认方式 |
| --- | --- | --- |
| 真实数据目录 | `dev-launch.ps1` 拒绝真实目录及子目录；debug 构建无 `GENSHIN_GO_DATA_DIR` 直接拒绝启动；所有存储路径经 `AppDataDir` 解析 | 脚本自测；`check-static.ps1` 守卫；Rust 单测 |
| 窗口/单实例 | 数据目录哈希命名互斥量 + 窗口属性唤回；不同目录互不干扰；同一目录第二实例退出并聚焦第一实例；默认目录单实例行为不变 | `instance::platform::tests`（不同目录共存、同目录阻塞与聚焦、窗口属性匹配、键规范化）；`apps/desktop` 检查 `nsh.json` `singleInstance=false` |
| 日志 | 应用文件日志写入 `<隔离数据目录>\logs`；`dev-launch.ps1` 同时把 `APPDATA` 指向 `<隔离数据目录>\roaming`，覆盖 NSH runner 日志 | `logging` 既有测试；脚本自测验证子进程环境 |
| 开机自启登录项 | 隔离数据目录下读取返回 `Unavailable`，写入明确拒绝，登录启动标记写入跳过；仅在真实数据目录下用户主动开启时才调用系统 `Run` 项 | `login_item_is_only_available_for_packaged_default_data_dir_runs` 等单测 |
| 更新检查/下载 | `updates/` 位于隔离数据目录，下载与状态只写隔离目录 | 既有 app update 单测 + 隔离数据目录不触碰安装目录的守卫 |
| 应用内更新/回滚/更新助手 | 隔离数据目录下 `install_downloaded`、`rollback`、`start_install`、`--internal-update-apply` 助手明确拒绝；启动清理不触碰当前安装目录残留 | `isolated_data_dir_refuses_install_rollback_and_helper_without_touching_install` |
| 安装器/卸载器 | 仓库的 Inno/便携安装流程不在 `dev-launch.ps1` 内执行；worker 不运行真实安装器/卸载器。真实构建验收只在临时 `-o`/`/DIR` 目录进行 | 文档约定；安装器验证记录（issue-189 等） |
| 应用 id / 更新身份 | `com.example.genshingo` 未改动；`nsh.json` 仅调整 `singleInstance` | `nsh_json_keeps_nsh_single_instance_disabled`；`check-static.ps1` 版本与清单检查 |

## 仍然共享的东西与注意事项

- **游戏安装目录**：隔离只覆盖应用数据目录，不复制也不隔离游戏本身。`dev-launch.ps1` 启动的隔离实例若在界面里选择/启动真实游戏目录，仍会读写该目录并启动真实游戏；worker 只能使用临时伪造或测试夹具目录，或只查看界面而不点击启动。
- **游戏目录旁的暂存目录**：游戏安装、增量更新、校验修复、预下载会在所选游戏目录的同级目录创建 `.genshin-go-install-*`、`.genshin-go-update-*`、`.genshin-go-verify-*`、`.genshin-go-preload-*` 暂存并在应用阶段写入游戏文件；若游戏安装在 `C:\Program Files\...`，这些暂存也会落在 `Program Files`。这些路径不受数据目录隔离保护，worker 不要在真实游戏目录上触发这些操作。
- **真实安装版目录与注册表**：`%LOCALAPPDATA%\Programs\Genshin-Go`、Inno 卸载项、开始菜单/桌面快捷方式与真实用户的 `HKCU\...\Run` 登录项默认保持不动；worker 不要运行真实安装器/卸载器。隔离模式下本应用不会写登录项或替换应用安装目录。
- **管理员/提权辅助路径**：内置抓包/插件注入需要的 UAC 与 `pktmon` 等系统能力不是数据目录隔离的一部分；测试使用 `GENSHIN_GO_CAPTURE_FIXTURE` 等夹具，真实 UAC/游戏登录仍属人工验证。自我提权（`restart_elevated` 与插件/抓包 helper）只在真实桌面入口（`#[native_components(windows)]` 与 `apps/desktop/src/lib.rs` 的原生模块入口）启用；`nsh test` 无头运行器只调用 `#[native_module]` 注册入口，`SUPPORTS_SELF_ELEVATION` 保持关闭，因此不会调用 `ShellExecute runas`。根组件 `App` 在未隔离的调试构建中也会拒绝挂载并退出，防止裸跑 `nsh test` 读写真实数据目录。
- **NSH `nsh test` / `cargo test` 直接运行**：仍需按 `README.md` 设置隔离 `GENSHIN_GO_DATA_DIR` 与离线夹具环境变量；`dev-launch.ps1` 只负责启动桌面应用。无头测试运行器不启用自我提权，不会弹 UAC；根组件在调试构建缺少 `GENSHIN_GO_DATA_DIR` 时会直接拒绝启动。
- **临时目录清理**：`dev-launch.ps1` 默认创建的 `%TEMP%\genshin-go-dev-*` 不会自动删除，确认应用退出后可手动清理；不要删除真实数据目录。

## 对应测试

- `crates/workbench/src/instance.rs`：数据目录键规范化、不同数据目录可同时持锁、同目录阻塞并在释放后可重新获取、按目录键聚焦已标记窗口、调试构建默认目录拦截策略。
- `crates/workbench/src/native_environment.rs`：登录项仅在打包且非隔离数据目录可用。
- `crates/workbench/src/app_update/install/tests.rs`：隔离数据目录拒绝应用内安装、回滚与更新助手且不改动安装文件。
- `apps/desktop/src/lib.rs`：`nsh.json` 的 `singleInstance` 保持关闭。
- `scripts/test-dev-launch.ps1`（全量 `check-windows.ps1` 执行）：默认临时目录、自定义 `-DataDir`、真实数据目录/子目录拒绝、缺失可执行文件拒绝、子进程环境变量实际传递、调用方环境恢复与 `-Build/-NoBuild` 互斥检查。
