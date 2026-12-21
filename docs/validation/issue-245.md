# #245 TSX 打包、发布校验与自更新链路验证记录

验证日期：2026-12-21。目标：确认 Genshin-Go 的 Windows release 打包、Inno Setup 安装器、发布产物校验与应用内自更新/回滚链路完整支持 #244 建立的 TSX 字节码产物布局，并记录隔离环境下的启动与采样基线。

环境：Windows 11，PowerShell 7，NSH 0.10.1（b799cb0），Inno Setup 6.7.3。所有打包、安装器冒烟、启动与内存采样均在 `%TEMP%` 独立临时目录下执行，每次启动独立设置临时 `GENSHIN_GO_DATA_DIR` 与 `APPDATA`；未读写真实用户数据目录，未改动本机已安装正式版（1.0.6）的程序目录，未触发 `app-release`。安装器冒烟只写临时 `/DIR` 并在前后备份/恢复本机既有正式版的 HKCU 卸载登记键与开始菜单快捷方式。

## 1. 打包、校验与安装器冒烟

打包命令沿用发布 profile 的 release 体积优化（`CARGO_PROFILE_RELEASE_OPT_LEVEL=s`、`LTO=fat`、`CODEGEN_UNITS=1`、`STRIP=symbols`），以正式 TSX 入口构建：

```powershell
nsh package App.tsx --target windows -o "$env:TEMP\gg245-release-package"
./scripts/build-agent.ps1 -Release -Destination "$env:TEMP\gg245-release-package\Genshin-Go"
Compress-Archive -LiteralPath "$env:TEMP\gg245-release-package\Genshin-Go" `
  -DestinationPath "$env:TEMP\Genshin-Go-1.0.0-windows-x86_64.zip" -Force
./scripts/assert-app-package.ps1 -ZipPath "$env:TEMP\Genshin-Go-1.0.0-windows-x86_64.zip" -Version 1.0.0
```

`Genshin-Go/` 与 zip 内含：`Genshin-Go.exe`、`nsh/bundle.nshc`（26,747 B）、`nsh/app.json`、`nsh/assets/nsh-updater.json`、`nsh/icon.ico`、`GenshinGoAgent/GenshinGoAgent.dll`，以及 `dxcompiler.dll` 等运行文件。`assert-app-package.ps1` 通过（单一根目录、无穿越/绝对路径/链接/重复条目，主程序/字节码包/图标/代理非空，`app.json` 与 `nsh-updater.json` 的 id/version 与发布版本一致）。

`scripts/build-installer.ps1` 基于同一份 `Genshin-Go/` 与 `Genshin-Go.iss` 生成安装器并通过 ProductVersion 校验；安装器冒烟只安装到 `%TEMP%\gg245-installer-smoke-...\Programs\Genshin-Go`（`/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOICONS /DIR=...`），断言安装后的主程序、`nsh/bundle.nshc`、`nsh/app.json`、`nsh/assets/nsh-updater.json`、`nsh/icon.ico`、`GenshinGoAgent/GenshinGoAgent.dll` 与 `unins000.exe` 均存在，且主程序、字节码包、代理与打包目录 SHA-256 一致，再静默卸载并断言程序目录消失。本机原有正式版（1.0.6）的卸载登记键与开始菜单快捷方式在冒烟后恢复为原内容。

| 产物 | 大小 |
| --- | ---: |
| `Genshin-Go.exe` | 43,321,344 B（41.31 MiB） |
| `nsh/bundle.nshc` | 26,747 B（26.1 KiB） |
| `GenshinGoAgent/GenshinGoAgent.dll` | 599,552 B（0.57 MiB） |
| `nsh/icon.ico` | 157,938 B |
| 便携 zip `Genshin-Go-1.0.0-windows-x86_64.zip` | 30,046,385 B（28.65 MiB），SHA-256 `ded2133830d62ad62eef81232751badbc746b1c4547fb7772ac41931e386e1c1` |
| 安装器 `Genshin-Go-Setup-1.0.0.exe` | 22,730,728 B（21.68 MiB），SHA-256 `3c59ab8d0b22595239c3bb6285490d94cd6316931e8f438f79b597c86eea8d00` |

## 2. 应用内更新与回滚

`crates/workbench/src/app_update/install.rs` 在安装前审计中统一校验主程序、字节码包 `nsh/bundle.nshc`、元数据 `nsh/app.json` 与 `nsh/assets/nsh-updater.json`、图标 `nsh/icon.ico` 与游戏内代理，拒绝重复条目、越界/链接路径、空字节码/空图标、元数据 id 或版本不一致、与目标更新版本不一致的归档，且拒绝发生在写回滚包之前。`swap_entries` 对主程序与 `nsh/`（含字节码包与元数据）等条目同批次改名替换，任一步骤失败按相反顺序回滚全部改名。

定向命令：`cargo test --locked -p genshin-go-workbench --lib app_update`，60 项全部通过。新增/覆盖场景：

- `update_swaps_executable_and_bytecode_as_one_batch`：临时安装目录真实替换后主程序、字节码包、元数据与代理同时为新版本，无暂存残留。
- `rollback_restores_executable_and_bytecode_together`：回滚归档将主程序与字节码包一起恢复为旧版本。
- `midway_swap_failure_restores_executable_and_bytecode`：在部分新旧条目已改名后注入冲突使替换半途失败，主程序、`nsh/bundle.nshc`、元数据与代理全部恢复为旧内容，暂存目录被清理。
- `corrupt_or_mismatched_archives_are_rejected_before_backup`：非 zip、缺字节码、空字节码、缺代理、元数据版本不一致、目标版本不一致、id 不匹配均被 `InvalidArchive` 拒绝，安装目录保持不变且不写回滚包。
- `backup_round_trip_keeps_one_archive_and_verifies_its_hash`：回滚归档包含 `nsh/bundle.nshc` 等完整程序文件并校验 SHA-256。
- `rollback_may_restore_a_pre_tsx_archive_without_bytecode`：升级前纯 Rust 版本生成、无字节码包的回滚归档仍可回滚；同一归档按下载更新校验时被拒绝。
- 原有穿越/链接/超限/暂存失败/隔离目录拒绝/中断恢复/manifest/下载续传等测试继续通过。

## 3. 打包产物启动前置钩子

用 `scripts/test-packaged-app.ps1 -AppDir <临时打包目录>/Genshin-Go` 在隔离临时数据目录运行打包后的 TSX 可执行文件：

- 第一实例在隔离目录正常打开首窗（941 ms）；同一数据目录再次启动的第二实例退出码 0、保留第一实例窗口；另一个数据目录的实例可并行打开首窗（933 ms）。
- 隐藏辅助进程分发在 UI 前生效：`--internal-inject-launch`（缺少参数）退出码 2；隔离数据目录下 `--internal-update-apply 999999 missing.zip` 退出码 1，均未打开窗口、未触发 UAC。

打包宿主通过 `apps/desktop/src/lib.rs` 的 `#[native_module]` 调用 `prepare_desktop_host()`，并在 `#[native_components(windows)]` 窗口创建前调用 `prepare_desktop_startup()`（开发目录守卫、按数据目录单实例锁、自提权标记），与纯 Rust 基线使用同一组函数，行为一致。同样本在 `App.tsx`/嵌入工作台中保留 `mark_current_main_window` 窗口标记调用。

## 4. 冷启动、内存与体积采样基线

使用更新后的 `scripts/measure-memory.ps1`（独立临时 `GENSHIN_GO_DATA_DIR` 与 `APPDATA=<DataDir>\roaming`，关闭自动刷新与自动更新检查）对解压后的打包产物采样，并对 `Genshin-Go-1.0.0-windows-x86_64.zip` 记录压缩包体积：

```powershell
./scripts/measure-memory.ps1 -AppPath "$env:TEMP\gg245-release-package\Genshin-Go\Genshin-Go.exe" `
  -ArchivePath "$env:TEMP\Genshin-Go-1.0.0-windows-x86_64.zip" -Label packaged-tsx -Seconds 15
```

采样结果（56 个采样点，离线隔离数据目录，`-Seconds 15`）：

| 指标 | 数值 |
| --- | ---: |
| 冷启动首个顶层窗口 | 2,312 ms |
| 稳态工作集均值 | 108.9 MB |
| 稳态私有内存均值 / 最小 / 最大 | 104.3 / 104.3 / 104.3 MB |
| 峰值私有内存 | 104.3 MB |
| 便携 zip 体积 | 30,046,385 B（28.65 MiB） |

56 个采样点中私有内存始终为 104.3 MB、工作集在 108.6–108.9 MB 间仅 0.3 MB 启动后收敛，未观察到持续增长或启动异常，无内存泄漏迹象。与 `docs/performance/baseline.md` 记录的旧纯 Rust 发布基线（启动器 53.54 MiB、便携 zip 19.82 MiB、首窗 312 ms、稳态私有 121.7 MB）相比，本 TSX 包启动器体积更小（41.31 MiB）、稳态私有内存更低（104.3 MB），但首次冷启动首窗显著更慢（2,312 ms）；与 #243 PoC 基线（启动器 35.75 MiB、字节码 26.4 KB、zip 16.51 MiB、安装器 14.07 MiB、稳态私有 61.8 MB）相比，本包启动器与 zip/安装器更大（当前仍携带全部旧 Rust UI 与 `dxcompiler.dll` 等运行文件）、稳态私有内存更高，但字节码包大小接近（26.1 KiB）且内存曲线平稳。冷启动与体积后续可在页面迁移收口（#254）后再做对比优化。

## 残余风险

- 安装器与便携包仍未做 Authenticode 签名（与既有发布一致）。
- 本机安装器冒烟只覆盖隔离临时目录，没有运行 `app-release.yml`；发布流水线改动仅通过静态审阅与本地同命令打包验证。
- 临时冒烟期间本机正式版 1.0.6 的卸载登记键与开始菜单快捷方式经备份/恢复后已还原为原版本信息，正式版程序目录与真实用户数据未改动；`AppUserModelId` / CLSID 键在临时冒烟脚本中若原本不存在会被清理。
