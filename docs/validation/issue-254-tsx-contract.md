# #254 纯 Rust 原生扩展收口与遗留 Rust UI 移除验证记录

验证日期：2026-12-22。目标：在全部 10 个 TSX 页面与打包自更新改造完成后，移除遗留 Rust UI 设计系统（`crates/ui` / `genshin-go-ui`）、旧页面视图与临时嵌入式 `Workbench` 壳，把工作台收敛为纯 TSX UI + 无 UI 依赖的 Rust 原生扩展，把离线交互夹具迁入 `genshin-go-workbench` 的 `feature = "fixture"` 注入层，并复测收口后的编译、打包与运行基线。

环境：Windows 11 专业版、i5-13600KF（20 逻辑核）、64 GB、rustc/cargo 1.100.1、NSH 0.10.1（`b799cb0`）、Inno Setup 6.7.3。全部编译、打包、截图、启动与内存采样均使用独立临时 `GENSHIN_GO_DATA_DIR` / `APPDATA` 或临时输出目录；未读写真实用户数据目录，未改动本机正式版（1.0.6），未运行真实游戏、真实安装器/卸载器或 UAC，未触发 `app-release`。

## 1. 收口范围与实现摘要

- **删除旧 Rust UI 层**：删除 `crates/ui/` 全目录、`apps/desktop/src/main.rs`、`crates/workbench/src/launcher/{embedded,home,sidebar,topbar,tests,...}` 与各页 `ui.rs` / 旧布局测试；`crates/workbench` 不再依赖 `genshin-go-ui` 或 `nsh-base`，只保留领域服务、纯 Rust 会话与 `genshin-go/native` 桥接投影。
- **单一 TSX UI 实现面**：全部界面源码继续收拢在 `ui/`（`ui/design/` 共享令牌、7 档字号、4px 网格与组件）；根 `App.tsx` / `ui/App.tsx` 通过原生 `BridgeHost` 的 `Ready` 事件握手，等运行时安装完成后才挂载 `AppShell`，避免页面初始订阅读到默认快照。
- **隔离夹具迁移**：离线模拟运行时、账号/设置/安装/抓包/插件环境与 `FixtureHost` / `ProfileHost` 迁入 `crates/workbench/src/fixture/`，仅由 `feature = "fixture"` + Windows 编译暴露；`tests/.fixture/lib.rs` 只注册夹具宿主与共享原生桥接，根与夹具入口共用生产 `AppShell`。`FixtureHost` 在 `重新打开启动器` 时释放旧运行时子所有者、重建运行时并触发新的 session generation；TSX 根按 generation 重新挂载 `AppShell`，等价模拟真实重启并释放旧监听/任务。
- **原生桥接可靠性**：设置/账号/首页/插件/祈愿订阅支持多监听器与 token 释放；TSX 端以 `delivered` 守卫避免初始 Promise 快照覆盖后续异步回调；`DisclosureSection` 展开内容使用 `<If>` 响应信号；账户续期文案统一为术语表「米哈游账号」。
- **静态与协作文档**：`scripts/check-static.ps1` 移除旧 `crates/ui` 规则并保留 TSX 零豁免设计门禁、根 `src/` 禁令、真实数据目录隔离与文档断链检查；`AGENTS.md`、`README.md`、`DESIGN.md`、`CODING_STANDARDS.md`、`GLOSSARY.md`、活跃 `docs/*` 与 `.agents/skills/{nsh,nsh-design-guides,ui-design-workflow,rust-skills}` 同步为 TSX UI + 纯 Rust 原生扩展现状；删除 3 个旧 Rust UI 专用夹具 `.windows/*.test.ts`，保留并更新 TSX 真实 Windows 键盘合同测试。

## 2. 全量验收结果

### 2.1 串行全量门禁

`./scripts/check-windows.ps1`（串行、退出码 0）全部通过：

- `check-static.ps1`：Rust 格式、零宽字符、架构边界/依赖分层、TSX 设计与组件规范门禁、测试/脚本真实数据目录隔离、NSH 版本与 MCP 配置同步、应用版本一致性、打包布局、协作文档链接与 `nsh check` 全部通过。
- `cargo clippy --locked --workspace --all-targets -- -D warnings`：通过，零告警。
- `cargo test --locked --lib`：`genshin-go-core` 285 passed / 7 ignored，`genshin-go-workbench` 375 passed / 2 ignored，`nsh-app-genshin-go` 3 passed；合计 663 passed / 9 ignored，0 failed。
- 脚本离线自测：Issue 同步脚本、通用子任务发布脚本、开发隔离启动脚本、每日游戏数据更新脚本全部通过。
- NSH 根项目 `nsh check` / `nsh test`：43 passed / 0 failed（App.test.tsx，临时隔离数据目录）。
- NSH 隔离夹具 `nsh check` / `nsh test`：92 passed / 0 failed（App.test.tsx 69、capture.test.ts 12、plugins-launch.test.ts 5、tsx-account.test.tsx 4、tsx-profile.test.tsx 2；独立临时 `GENSHIN_GO_DATA_DIR` 与 `APPDATA`）。

### 2.2 真实 Windows 窗口键盘/对话框合同

在独立临时数据目录（`playtime-dialog` / `settings-dialogs` 先用 `seed_ui_fixture` 预置隔离数据）下逐个运行并通过：

- 根项目：`.windows/confirm-dialog.test.tsx`、`.windows/account-history-dialog.test.tsx`、`.windows/plugins-dialogs.test.tsx`、`.windows/playtime-dialog.test.tsx`、`.windows/settings-dialogs.test.tsx`（5/5 通过）。
- 隔离夹具：`tests/.fixture/.windows/tsx-account-dialogs.test.tsx`（2 个用例）、`tests/.fixture/.windows/tsx-profile-dialog.test.tsx`（1 个用例），3/3 通过。

覆盖默认焦点在「取消」、Enter/Escape 安全取消、Tab 焦点陷阱、确认执行与关闭后焦点归还；测试进程在无头/真实 Windows 宿主下均未触发 UAC。

### 2.3 截图核验

`./scripts/capture-ui.ps1 -Seeded -Page home` 通过并生成 6 张隔离数据截图（`light/dark × wide/narrow/max`，共 `1040×720`、`760×600`、`1920×1080`），脚本的纯黑帧与双主题亮度断言通过（亮/暗宽窗 `meanLuma` 分别为 240.3 / 54.2）。人工查看 `home-light-wide.png` 与 `home-dark-wide.png`：侧栏、顶栏、首页主卡与每日签到/数据空间卡片布局、令牌对比与窄窗约束正常，无旧 Rust UI 残留或空白页。

## 3. 收口后编译耗时基线

测量机器同上，均使用仓库根默认 `.cargo/config.toml`（`jobs = 10`、dev/test `debug = 1`），实测命令与结果：

| 场景 | 命令 / 条件 | 实测耗时 |
| --- | --- | ---: |
| 新工作区冷编译 | 纯临时空 `CARGO_TARGET_DIR`，`CARGO_NET_OFFLINE=true`，`cargo check --locked --workspace --all-targets` | **70.6 s**（cargo 报告 1m 10s；临时 target 1,374,782,734 B，测量后已清理） |
| Rust 增量编译 | 触碰 `crates/workbench/src/accounts/bridge.rs` 后 `cargo check --locked --workspace --all-targets`（热 target） | **10.76 s** |
| TSX-only 改动类型检查 | 只触碰 `ui/shell/AppShell.tsx`，`nsh check`（热缓存） | **2.97 s**（TSX 改动不触发 Rust 重新编译） |
| TSX-only 改动单测 | 只触碰 `ui/shell/AppShell.tsx`，`nsh test App.test.tsx --filter "navigates the ten workbench pages"` | **1.64 s** |
| 发布打包构建 | 临时输出目录，release overrides（`opt-level=s`、`LTO=fat`、`codegen-units=1`、`strip=symbols`），`nsh package App.tsx --target windows` | **365.8 s**（含 release runner 冷/增量构建；安装器编译另 10.8 s） |

结论：纯 UI 改动只走 `nsh check`/TSX bundle（约 3 s 级），不触发 Rust 业务/依赖重建；Rust 侧增量仍约 10.8 s；冷工作区 `cargo check` 约 71 s，显著低于收口前带 `crates/ui` 与 Rust 页面视图时的 clippy/check 耗时（历史对照见 `docs/performance/build-config.md` 的 199 s 级记录，口径为 clippy 全目标且机器共享，仅作量级参考）。

## 4. 打包产物与体积基线

全部在 `%TEMP%` 独立输出目录完成，未运行安装器或卸载器：

```powershell
nsh package App.tsx --target windows -o <temp>/package
./scripts/build-agent.ps1 -Release -Destination <temp>/package/Genshin-Go
Compress-Archive -LiteralPath <temp>/package/Genshin-Go -DestinationPath <temp>/Genshin-Go-1.0.0-windows-x86_64.zip
./scripts/assert-app-package.ps1 -ZipPath <temp>/Genshin-Go-1.0.0-windows-x86_64.zip -Version 1.0.0
./scripts/build-installer.ps1 -AppDir <temp>/package/Genshin-Go -IssPath <temp>/package/Genshin-Go.iss -OutputPath <temp>/Genshin-Go-Setup-1.0.0.exe
```

`assert-app-package.ps1` 通过（28.14 MiB，单一根目录 `Genshin-Go/`，关键文件齐全，版本 1.0.0）；安装器 `build-installer.ps1` 通过并输出 SHA-256。产物大小：

| 产物 | 大小 | 对比 #245（移除 Rust UI 前） |
| --- | ---: | --- |
| `Genshin-Go.exe` | 41,274,368 B（39.36 MiB） | 43,321,344 B（41.31 MiB）→ **−1.95 MiB / −4.7%** |
| `nsh/bundle.nshc` | 453,673 B（443.0 KiB） | 26,747 B（26.1 KiB）→ 全部 10 页 TSX 进入单一 bundle，按预期增大 |
| `dxcompiler.dll` 等 NSH 运行文件 | `dxcompiler.dll` 22,462,304 B（21.42 MiB） | 保留，仍是包体主要组成 |
| `GenshinGoAgent/GenshinGoAgent.dll` | 599,552 B（0.57 MiB） | 基本一致（599,552 B） |
| 便携 zip `Genshin-Go-1.0.0-windows-x86_64.zip` | 29,510,377 B（28.14 MiB），SHA-256 `a08b5ff9241574676b4e798f7ed436d9d5ee4a0cfa43eabf619e3c8b790e255c` | 30,046,385 B（28.65 MiB）→ **−0.51 MiB / −1.8%** |
| 安装器 `Genshin-Go-Setup-1.0.0.exe` | 22,430,908 B（21.39 MiB），SHA-256 `f278a5e75d75df5c650857519d7d624efa62fc7d7f08390baa8cb4e93e941203` | 22,730,728 B（21.68 MiB）→ **−0.29 MiB / −1.3%** |

与 #243 PoC 基线（启动器 35.75 MiB、字节码 26.4 KB、便携 zip 16.51 MiB、安装器 14.07 MiB）相比，当前启动器/zip/安装器仍更大：`dxcompiler.dll` 约 21.4 MiB 与 NSH 运行时占据主要体积，而字节码包因承载全部 TSX 页面增至 443 KiB；#254 已移除旧 Rust UI 依赖及其编译产物，但未改动 NSH 打包工具链，故仍高于 PoC 目标。

## 5. 冷启动与稳态内存基线

使用更新后的 `scripts/measure-memory.ps1`（独立临时 `GENSHIN_GO_DATA_DIR` 与 `APPDATA`，禁用资料库自动刷新、自动更新与外部图片源，`-Seconds 15`，58 个采样点）对刚打包的 `Genshin-Go.exe` 采样：

```powershell
./scripts/measure-memory.ps1 -AppPath <temp>/package/Genshin-Go/Genshin-Go.exe `
  -ArchivePath <temp>/Genshin-Go-1.0.0-windows-x86_64.zip -Label issue-254-tsx -Seconds 15
```

| 指标 | #254 收口后 | #245（收口前） | #243 PoC 基线 |
| --- | ---: | ---: | ---: |
| 冷启动首个顶层窗口 | **874 ms** | 2,312 ms | — |
| 稳态工作集均值 | **108.4 MB** | 108.9 MB | — |
| 稳态私有内存均值（最小/最大） | **107.9 MB（107.9 / 107.9）** | 104.3 MB（104.3 / 104.3） | 61.8 MB |
| 峰值私有内存 | **107.9 MB** | 104.3 MB | — |
| 便携 zip 体积 | **28.14 MiB** | 28.65 MiB | 16.51 MiB |

58 个采样点私有内存全程恒定 107.9 MB、工作集 108.4 MB，无持续增长或启动异常；冷启动首窗从 #245 的 2,312 ms 降至 874 ms（不同运行环境/缓存下有噪声，但明显改善）。稳态私有内存较 #245 略高约 3.6 MB，主要来自全量 TSX 页面/桥接订阅进入单一 QuickJS bundle；距 #243 PoC 61.8 MB 仍有约 46.1 MB 差距，属于保留 NSH/QuickJS/wgpu/`dxcompiler` 运行时的已知架构成本，需后续在 NSH 运行时/打包层面继续优化。

## 6. 残余风险与未执行项

- 便携包与安装器未做 Authenticode 签名（与既有发布链路一致）；本次只验证了打包与结构校验，未执行安装器安装/卸载冒烟。
- `dxcompiler.dll`（21.42 MiB）与 NSH 运行时仍使包体显著大于 #243 PoC；`bundle.nshc` 增至 443 KiB 是全部页面统一 TSX 化的预期结果。
- 稳态私有内存仍高于纯 Rust PoC（107.9 MB vs 61.8 MB），目前各采样点稳定且无泄漏趋势。
- 未触发 `app-release`，未触摸真实安装版、真实游戏目录、真实用户数据目录或 UAC；#243 父 Issue 保持打开，不随本记录关闭。
