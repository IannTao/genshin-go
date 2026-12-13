# #188 安装器实机验收（按用户安装 / 升级 / 卸载 / 应用内更新）

验证日期：2026-12-13。目标：用真实 `nsh package` 产物与真实 NSIS 安装器走通按用户安装、快捷方式、覆盖升级、运行中检测、卸载保留/删除数据，以及安装版下的 `--internal-update-apply`。

环境：Windows 11 专业版 10.0.26300、rustc 1.100.1、NSH 0.9.0、NSIS 3.13.0（官方 `nsis-3.13.zip`，2,363,925 B，SHA-256 `A6962E059BB512A751911CC5015BF5FDE991C3EAFADDFB6DEE0D6AD4DA3B68AD`）。全部安装、升级、卸载都指向临时目录 `...\Temp\opencode\gg-188\`；应用以 `GENSHIN_GO_DATA_DIR` 指向临时数据目录运行。没有创建 `%LOCALAPPDATA%\Programs\Genshin-Go`，也没有读写真实 `%LOCALAPPDATA%\Genshin-Go` 的内容。

## 构建产物

```powershell
./scripts/package-nightly.ps1 -ZipPath ...\Genshin-Go-1.0.0-windows-x86_64.zip
./scripts/build-installer.ps1 -AppDir ...\out `
  -OutputPath ...\Genshin-Go-Setup-1.0.0.exe `
  -ChecksumPath ...\Genshin-Go-Setup-1.0.0.exe.sha256 `
  -NsisPath ...\nsis-3.13\makensis.exe
```

| 产物 | 大小 | SHA-256 |
| --- | ---: | --- |
| `Genshin-Go-1.0.0-windows-x86_64.zip` | 24,376,386 B | 与本 Issue 无关的 zip 清单口径，见发布流水线 |
| `Genshin-Go-Setup-1.0.0.exe` | 18,156,745 B | `fa6a67ede5b63bf57db4b9b80a24b47134fc50202f8246fe4137d2274b2737e1` |
| `Genshin-Go-Setup-1.0.1.exe`（升级/更新验收用） | 18,156,095 B | `cbf84e136cd053eee56cceb0378b73a73406422c131a8dd59f489ad2f7b09e0a` |

安装器版本资源：`ProductVersion=1.0.0`、`FileVersion=1.0.0.1`；安装后的 `Genshin-Go.exe` 也是 `1.0.0` / `1.0.0.1`，与 `nsh.json` 和 `nsh/app.json` 一致，关于页读取的就是 `nsh/app.json`（`crates/workbench/src/app_version.rs` 有对应单测）。

1.0.1 验收包只改 `nsh/app.json` 与 `nsh/assets/nsh-updater.json` 的版本并加入 `issue-188-1.0.1.txt` 标记，用来证明替换来自构造包。

## 安装

```powershell
$install = '...\run2\Programs\Genshin-Go'
Start-Process ...\Genshin-Go-Setup-1.0.0.exe -ArgumentList '/S', "/D=$install" -Wait
```

- 退出码 0；`Genshin-Go.exe`、`nsh/`、`GenshinGoAgent/`、`unins000.exe` 与根目录 `dxcompiler.dll` 等全部就位。
- 安装后逐文件比对 `Genshin-Go.exe`、`nsh/app.json`、`GenshinGoAgent/GenshinGoAgent.dll`、`dxcompiler.dll` 与 zip 解压目录，SHA-256 全部一致。
- 开始菜单 `Genshin-Go.lnk` 创建；静默安装默认不创建桌面快捷方式；`/S /DESKTOPSHORTCUT=1` 时桌面 `Genshin-Go.lnk` 创建。
- `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Genshin-Go` 存在，`DisplayName=Genshin-Go`、`DisplayVersion=1.0.0`、`Publisher=Genshin-Go`、`InstallLocation` 指向安装目录、`UninstallString`/`QuietUninstallString` 指向 `unins000.exe`。
- 安装器 PE 清单为 `requestedExecutionLevel level="asInvoker"`，全程无 UAC 提示；`HKCU\...\Run` 没有新增自启项。
- 安装版启动：以 `GENSHIN_GO_DATA_DIR=...\run2\data` 启动 `Genshin-Go.exe`，进程存活且数据目录生成 `launcher.sqlite3`、`encyclopedia-v3.json` 等文件。
- GUI（UIA 驱动）走通欢迎页 → 安装选项页；选项页显示固定安装目录、数据目录与“创建桌面快捷方式（默认只创建开始菜单项）”，取消时出现 MUI 中止确认。未在 GUI 中真正安装到默认目录，避免影响本机真实数据。

## 运行中安装

在应用运行（8 秒后仍在运行）时执行 `Genshin-Go-Setup-1.0.0.exe /S /D=<安装目录>`：

- 退出码 2；安装目录内 `Genshin-Go.exe` 的 SHA-256 未变化，没有写入任何文件。
- GUI 分支调用同一探测函数 `CheckAppRunning`，失败时显示“请退出应用（包括托盘中的窗口）后点击重试”的 Retry/Cancel 提示。

## 应用内更新（安装版）

```powershell
$env:GENSHIN_GO_DATA_DIR = '...\run2\data'
Start-Process "$install\Genshin-Go.exe" -ArgumentList `
  '--internal-update-apply', '999999', '...\Genshin-Go-1.0.1-windows-x86_64.zip' -Wait
```

- helper 退出码 0；`nsh/app.json` 变为 1.0.1，构造包的 `issue-188-1.0.1.txt` 出现，`nsh` 与 `GenshinGoAgent` 内旧条目被替换。
- `unins000.exe` 仍在安装目录，`HKCU` 卸载项与开始菜单快捷方式仍在；`.nsh-updater-old-*` 与 staged 目录没有残留。
- 数据目录 `updates/state.json` 为 `phase=done`，消息“已安装版本 1.0.1”；helper 重启的新进程运行在新版本上。
- 结论：`Installation::current` 依赖的 `nsh/app.json` + `nsh/assets/nsh-updater.json` 结构、`can_install()` 在 `%LOCALAPPDATA%\Programs` 的写探针都成立；`nsh-updater` 0.9.0 的 `installer_owned` 会保留 `unins` + 三位数字 + `.exe` 的条目，因此卸载器命名为 `unins000.exe` 后不会被应用内更新删除。无需修改更新逻辑。

## 覆盖升级

先静默安装 1.0.0，写入数据目录标记 `user-setting.txt`，再对同一目录静默安装 1.0.1：

- 退出码 0；`nsh/app.json` 变为 1.0.1，`DisplayVersion` 变为 1.0.1，`nsh/` 与 `GenshinGoAgent/` 由新包重建。
- `GENSHIN_GO_DATA_DIR` 下的用户数据标记、SQLite 与 `updates/` 均保留；开始菜单项与卸载器仍在。

## 卸载

静默卸载通过轮询程序目录消失判断完成（NSIS 卸载器会复制到 `%TEMP%\~nsu*.tmp` 后重新执行，启动器进程会先返回）。

| 场景 | 结果 |
| --- | --- |
| `/S`，程序未运行 | 程序目录（含根目录 `dxcompiler*`、`unins000.exe`、标记文件）完全删除；开始菜单与桌面快捷方式删除；`HKCU` 卸载项删除；数据目录与标记保留 |
| `/S /DELETEUSERDATA=1` | 同上，且数据目录被删除 |
| 应用运行中 `/S` | 卸载器中止并保留目录与卸载项；GUI 分支显示 Retry/Cancel 提示 |
| GUI 勾选“同时删除本地数据”后点卸载 | 出现二次确认 MessageBox（“确定要同时删除本地数据吗？…此操作不可撤销”）；选“否(&N)”后继续卸载但保留数据，程序目录与卸载项被清理 |

GUI 卸载页显示“将删除程序目录”和“用户数据默认保留在（`GENSHIN_GO_DATA_DIR` 指向的临时目录）”，复选框默认不勾选。

## 验收中修正的问题

1. 第一版卸载器只删 `nsh/`、`GenshinGoAgent/`、exe 与卸载器，根目录的 `dxcompiler.dll` 等文件残留，导致卸载后目录仍存在。改为在专用目录上 `RMDir /r "$INSTDIR"`（目录与数据目录重合时只用非递归删除），复测后目录完全消失。
2. 卸载运行中检测最初用“以追加方式打开 exe”的探针，匹配不到正在映射的镜像。改为直接尝试删除主 exe：运行中删除失败即判定为正在运行，成功时也完成了本次卸载要做的删除。
3. 安装器的中文脚本在默认 ACP 下编译失败，构建脚本固定传 `makensis /INPUTCHARSET UTF8`。

## 剩余

- CI 发布步骤尚未在 GitHub Actions 上实际跑过（本地已验证同一脚本与同一 NSIS 版本）；合并后第一次 `App release` 会回读安装器哈希与版本。
- 未做 Authenticode 签名，SmartScreen 提示按文档为预期行为。
