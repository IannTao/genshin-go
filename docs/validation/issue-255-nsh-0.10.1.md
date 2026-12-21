# #255 升级 NSH 0.9.0 → 0.10.1 验证记录

验证日期：2026-12-21。目标：把全部 `nsh-*` 依赖从 0.9.0 升到 0.10.1，迁移 0.10.x
破坏性改动，补强测试进程隔离并修复 `nsh test` 连续触发 UAC 的问题，复验 Rust、
NSH 根组件与隔离夹具测试、静态门禁与文档/技能同步。

## 版本清单

| 位置 | 内容 |
|---|---|
| `Cargo.lock`（根工作区） | `nsh-base`、`nsh-core`、`nsh-engine`、`nsh-macros`、`nsh-package`、`nsh-platform-{apple,linux,macos,windows}`、`nsh-updater` 全部为 0.10.1；无旧 `nsh-*` 版本残留 |
| `apps/desktop/Cargo.toml` | `nsh-core = "=0.10.1"`（`svg`）；Windows/Linux 平台 crate 为 `=0.10.1`、`default-features = false` + `webp`；macOS 平台 crate 为 `=0.10.1`、`default-features = false` |
| `crates/ui/Cargo.toml` | `nsh-core = "=0.10.1"`（`svg`）、`nsh-base = "=0.10.1"` |
| `crates/workbench/Cargo.toml` | `nsh-core = "=0.10.1"`（`svg`）、`nsh-base = "=0.10.1"`、`nsh-updater = "=0.10.1"` |
| `tests/.fixture/Cargo.toml` + 独立 `Cargo.lock` | `nsh-core = "=0.10.1"`；锁文件重新生成，`nsh-base/core/macros/package/updater` 均为 0.10.1 |
| `.nsh/`（生成目录，已忽略） | 由 0.10.1 CLI 的 `nsh check` / `nsh test` 重建；`.nsh/rust/Cargo.lock` 与 `.nsh/rust-describe/Cargo.lock` 中 `nsh-*` 均为 0.10.1 |
| `.github/actions/install-nsh/action.yml` | `v0.9.0` 改为 `v0.10.1`，Windows zip SHA-256 为 `85f8fd4be215834b92863a0fe882bab6fd4a35873017730331e6d3f253d0b896`（与 GitHub Release asset digest 一致） |
| 本机 CLI | `nsh --version` = `nsh 0.10.1 (b799cb0)`，与 manifest pin 对齐 |

`cargo tree --locked --workspace` 中的 `nsh-*` 仅出现 0.10.1（另加本仓
`nsh-app-genshin-go 1.0.0`）；`cargo tree --locked -d` 无旧 `nsh-*` 版本残留。

上游 v0.10.0 是 854 个 PR 的大版本（新扩展包 API、QuickJS/wgpu 升级、若干 Rust
struct/enum 字段与行为变化），v0.10.1 为修复与性能版本，明确声明不改变 API，仅需
版本升级。上游迁移要点与本仓对应处理见下。

## 破坏性改动分类与处理

### 1. Rust 结构体新增字段与 `..Default::default()`

0.10.0 给 `element::Environment` / `platform::Environment`、`ScrollBehavior`、
`ResolvedTextStyle`、`AccessibilityValue` 等新增字段。`crates/ui/src/components.rs`
构造 `AccessibilityValue` 时补 `..Default::default()`；其余本仓未直接构造的
`Environment` / `ScrollBehavior` 等由依赖类型默认值兼容。`cargo check --locked
--workspace --all-targets` 与 Clippy 通过。

### 2. `nsh-updater` 与安装器/自更新兼容性

- 0.10.0 把 `nsh_updater::Config::check_package` / `check_extension` 参数改为
  `&HostProfile`，并给 `Config` 增加 `extensions` 字段；0.10.1 无新增 API 变更。
  本仓的应用更新器（`crates/workbench/src/app_update.rs`）自己解析并校验
  `latest.json` 记录，只使用 `nsh_updater::{Download, sha256, install::Installation,
  CONFIG_ASSET, Error}`，不调用 `check_package` / `check_extension`，这些 API 在
  0.10.1 保持兼容。
- 对比 0.9.0 与 0.10.1 的 `nsh-updater/src/install.rs`：Windows 的逐条目替换、
  回滚、`.nsh-updater-*` 清理与 `installer_owned()`（保留 Inno Setup 的
  `unins000.exe/.dat/.msg`）逻辑未变；0.10.0 的变化仅在 macOS `.app` 的
  `Contents` 替换与文档。
- 0.10.x 打包侧变化（Windows 卸载器按应用声明的数据路径清理、SVG 图标、包清单
  增加宿主能力声明等）不影响本仓当前的单根目录便携 zip + Inno Setup 安装器流程；
  `scripts/assert-app-package.ps1`、`scripts/build-installer.ps1` 与
  `app-release.yml` 的目录/版本/SHA-256 校验无需改动。`docs/app-installer.md`
  仍按 `nsh 0.10.1` 的 `nsh package --target windows` 行为记录。

### 3. 0.10.x 行为与命名变化核查

- 0.10.0 测试/响应式行为变化：effects 在事件处理后统一执行、焦点退出先于进入、
  输入法/焦点按窗口隔离、样式值检查更严格、`app.type/clear/submit` 保持输入模态。
  本仓 `App.test.tsx` 与 `tests/.fixture` 的 TSX 用例未依赖旧时序，升级后全部通过。
- `ScreenAnimation::Shared` / 新 `EventKind` / `Key::PrintScreen` / `Op::CreateTemplate`
  / `VerticalAlign` 新变体 / `WindowLevel` 非穷尽枚举 / `Contents` 非穷尽结构体等
  变化的路径本仓未使用或由 `cargo check` 确认无编译影响。
- 0.10.1 仅要求 `nsh test --target` 开发宿主处理 `TestStep::PressButton` 新变体；
  本仓没有自定义 NSH 开发宿主，不受影响。
- 0.10.0 测试语义变化（`app.type` / `app.clear` / `app.submit` 保持输入模态）与
  0.9 文档中已有的无头平台默认值适配继续由现有 TSX 测试覆盖。

### 4. UI 与文档/技能同步

- `crates/ui`、`crates/workbench` 依赖升级；`DESIGN.md`、`.agents/skills/nsh/SKILL.md`、
  `.agents/skills/nsh-design-guides/SKILL.md` 与 `references/motion-gate.md` 的版本/
  upstream commit/tag 同步到 0.10.1（`b799cb02bf7b01ffec81b2d2df6b42fee56f9b74`）。
- `.agents/skills/nsh/SKILL.md` 增加“测试永不提权（Tests Never Elevate）”项目规则；
  `docs/dev-isolation.md`、`README.md`、`docs/adr/0010-elevation-handshake.md` 同步
  测试运行器不提权、调试根组件拒绝未隔离数据目录以及 fixture 数据目录隔离。
- `docs/app-installer.md`、`apps/desktop/Cargo.toml` 与源码文档中的 0.9 版本说明
  更新到 0.10.1；历史 `docs/validation/` 记录保持原样，仅新增本记录。

## UAC 问题定位与修复

### 根因

在未设置 `GENSHIN_GO_DATA_DIR` 的裸 `nsh test` 中：

1. `nsh test` 生成的 `.nsh/rust/test` 无头运行器把 `apps/desktop` 作为普通依赖链接，
   不经过 `main.rs` 的真实入口；它调用 `#[native_module]` 注册函数注册 `App`，
   而该注册路径原先在 `prepare_desktop_host()` 中无条件把 `SUPPORTS_SELF_ELEVATION`
   置为 `true`。
2. 根组件 `App` 挂载时调用 `WorkbenchRuntime::native()`，创建真实
   `NativeDesktopHost` 并通过 `AppDataDir::resolve_default()` 读取默认数据目录
   `%LOCALAPPDATA%\Genshin-Go\settings.json`。该真实设置里已开启
   `startup.launch_as_admin = true`（#214 功能）。
3. 每个 `App.test.tsx` 用例 `open(".")` 都新建根组件，`mount_startup_launch` 的
   effect 触发 `evaluate_startup_launch` → `NativeDesktopHost::restart_elevated`
   → `ShellExecuteExW("runas", current_exe)`。无头测试运行器里 `quit()` 不会终止
   运行器，于是每个用例都再拉起一个同名的提权子进程，连续弹出 UAC（约 1 分钟内
   11 次同名 `nsh-app-nsh-app-genshin-go-test.exe`）。
4. 这是应用/测试边界缺少保护导致的既有隐患，并非 NSH 0.10.1 引入的 API 回退；
   平时 `scripts/check-windows.ps1` 会为 `nsh test` 设置隔离临时
   `GENSHIN_GO_DATA_DIR`（默认 `launch_as_admin = false`），裸跑才触发真实设置。

### 修复

1. **只在真实桌面入口启用自我提权**：`process::prepare_desktop_host()` 不再设置
   `SUPPORTS_SELF_ELEVATION`；新增 `enable_self_elevation()`，
   仅由直接入口 `apps/desktop/src/main.rs` 调用
   `enable_desktop_self_elevation()`，以及 NSH 生成的 Windows 宿主/打包运行器经
   `#[native_components(windows)]` → `prepare_desktop_startup()` 启用。无头测试
   运行器只触发 `#[native_module]`，不触发 `native_components`，因此
   `NativeDesktopHost::elevation_status()` 返回 `Unsupported`，
   `restart_elevated()`、插件注入与内置抓包提权均返回不支持，不会调用
   `ShellExecute runas`。
2. **根组件隔离守卫**：`workbench::App` 在挂载 `WorkbenchRuntime::native()` 前检查
   `refuse_unusable_development_launch()`；未设置隔离 `GENSHIN_GO_DATA_DIR` 的调试
   构建直接输出说明并以退出码 2 退出，避免裸跑 `nsh test` 读/写真实用户数据目录。
3. **脚本隔离补齐**：`scripts/check-windows.ps1` 为根项目与隔离夹具 `nsh test`
   分别创建并清理独立临时 `GENSHIN_GO_DATA_DIR`（含 `-ParallelNsh` 子进程环境），
   配合临时 `APPDATA` 隔离 NSH 宿主日志/数据；运行后恢复调用方环境。
4. **回归测试**：`native_environment::tests::native_desktop_never_requests_elevation_without_a_desktop_entry`
   断言未启用桌面入口时 `NativeDesktopHost::restart_elevated()` 返回
   `Unsupported`；现有 `instance` 调试守卫测试继续覆盖隔离判断。

## 验证结果

### 静态门禁

2026-12-21 `./scripts/check-static.ps1` 通过：Rust 格式检查、零宽字符检查、架构边界与
依赖分层、工作台 UI 规范门禁、测试与脚本真实数据目录隔离、NSH 版本与 MCP 配置同步、
应用版本一致性、协作与技能文档链接全部通过。

### NSH 根项目与隔离夹具

先运行 `./scripts/check-windows.ps1 -OnlyNsh` 单独验收（临时隔离
`GENSHIN_GO_DATA_DIR` 与 `APPDATA`，零 UAC）：

- 根项目 `nsh check` / `nsh test`：通过，37 个 TSX 用例全部通过；`apps/desktop`
  Rust 单测 3 个通过。
- 隔离夹具 `nsh check` / `nsh test`：通过，86 个用例全部通过（`App.test.tsx` 69、
  `plugins-launch.test.ts` 5、`capture.test.ts` 12）。

### 全量门禁

2026-12-21 `./scripts/check-windows.ps1` 全量通过（退出码 0），涵盖：

- `check-static.ps1`、Issue 同步/子任务发布/开发隔离/每日游戏数据更新脚本离线测试；
- `cargo clippy --locked --workspace --all-targets -- -D warnings`；
- `cargo test --locked --lib`：`genshin-go-core` 285 passed / 7 ignored、
  `genshin-go-ui` 18 passed、`genshin-go-workbench` 490 passed / 3 ignored、
  `nsh-app-genshin-go` 3 passed（含新增提权拒绝回归测试）；
- 根项目 `nsh check` / `nsh test`：37 passed / 0 failed（临时隔离数据目录）；
- 隔离夹具 `nsh check` / `nsh test`：86 passed / 0 failed（独立临时
  `GENSHIN_GO_DATA_DIR` 与 `APPDATA`）。

### 打包/安装器针对性验证

- 静态核查：v0.10.0 的 `nsh_updater::Config::check_package` / `check_extension`
  `&HostProfile` 参数变化未影响本仓自有更新清单校验；Windows `install.rs` 的替换、
  回滚和 `installer_owned()` 保留卸载器规则与 0.9.0 一致；`assert-app-package.ps1`、
  `build-installer.ps1`、`app-release.yml` 的 NSH 打包输出契约无需修改。
- 隔离打包冒烟（2026-12-21，临时 `%TEMP%` 输出目录，`CARGO_NET_OFFLINE=true`，不触碰
  真实用户数据/安装目录）：`nsh package --target windows` 成功生成
  `Genshin-Go/`、`Genshin-Go.iss` 与 `Genshin-Go-1.0.0-windows-x86_64.zip`；
  `scripts/build-agent.ps1 -Release` 产出 `GenshinGoAgent/GenshinGoAgent.dll`；
  `scripts/build-installer.ps1`（Inno Setup 6.7.3）成功编译
  `Genshin-Go-Setup-1.0.0.exe`（21,351,654 B，SHA-256
  `45ff94409c5a196ff79c0e2a9a28136ebaa88ac7e7d0980bf6e3f43024102e19`）；
  `scripts/assert-app-package.ps1` 断言通过（zip 28,124,197 B，单一根目录
  `Genshin-Go/`，关键文件与 id/version 一致）；打包后临时输出已清理。未执行真实
  安装/卸载或替换本机安装目录，安装版应用内更新的 `nsh-updater` 路径由静态对比与
  `genshin-go-workbench` 490 个 Rust 单测（含 `app_update` 套件）覆盖。

## 残余风险

- `launch_as_admin` 是面向真实用户的持久设置；故意在隔离数据的 `nsh test
  --target windows` 或真实桌面启动中预置 `launch_as_admin = true` 时，真实桌面
  入口仍会按产品预期请求一次 UAC（并在拒绝后不自动重试）。默认 CI、脚本化无头
  `nsh test` 与隔离夹具不会触发。
- NSH 0.10.1 上游本身不提供测试进程的系统调用沙箱；本仓通过“仅真实桌面入口启用
  提权 + 根组件未隔离拒绝挂载 + 脚本隔离数据目录”保证测试安全，新的测试不能
  绕过 `App` 直接构造 `NativeDesktopHost` 并调用真实 `runas`。
