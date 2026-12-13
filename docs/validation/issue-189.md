# #189 NSH 内置 Inno Setup 安装器实测与切换验收

验证日期：2026-12-13。目标：确认 NSH 0.9.0 的 `nsh package --target windows` 是否产出 Inno Setup 脚本与安装器；若支持，则切换到内置安装器并验证安装、升级、卸载、静默与运行中检测行为，与 #188 等价。

环境：Windows 11 专业版 10.0.26300、PowerShell 7.6.11、rustc 1.100.1、NSH 0.9.0（`24aaed6`）、Inno Setup 6.7.3（winget `--scope user`，安装器哈希 `9C73C3BAE7ED48D44112A0F48E66742C00090BDB5BEF71D9D3C056C66E97B732`）。所有安装、升级、卸载都指向 `...\Temp\gg189-*` 临时目录；应用以 `GENSHIN_GO_DATA_DIR` 指向临时数据目录运行。最后一次默认位置验收安装到 `%LOCALAPPDATA%\Programs\Genshin-Go` 后立即卸载，未读写真实 `%LOCALAPPDATA%\Genshin-Go` 内容。

## 1. 原生支持结论

**支持。** `nsh package --help` 没有列出 `.iss` / `setup.exe`，但 0.9.0 的二进制包含 Inno Setup 生成与 ISCC 查找逻辑；实测命令：

```powershell
nsh --version
# nsh 0.9.0 (24aaed6)

nsh package --target windows -o ...\gg189-package
```

输出：

```
built the Windows runner of nsh-app-genshin-go (5m 59s)
packaged ...\gg189-package\Genshin-Go and ...\Genshin-Go.zip
built the installer ...\gg189-package\Genshin-Go-setup.exe
```

目录内容：

```
Genshin-Go\                         程序目录（exe + nsh/）
Genshin-Go.zip                      同内容 zip
Genshin-Go-1.0.0-windows-x86_64.zip nsh 生成的更新包
Genshin-Go.iss                      Inno Setup 脚本（3,249 B）
Genshin-Go-setup.exe                Inno 编译的安装器（18,584,557 B）
```

`Genshin-Go.iss` 的关键设置与 #188 目标一致：`AppId=com.example.genshingo`、`DefaultDirName={autopf}\Genshin-Go`、`PrivilegesRequired=lowest`、`CloseApplications=force`、开始菜单 + 可选桌面快捷方式、`unins000.exe` 卸载器、安装/卸载时删除 AppUserModelID 与自启项。

但 NSH 自带的 `Genshin-Go-setup.exe` 在 `scripts/build-agent.ps1` 之前生成，**不含** `GenshinGoAgent/GenshinGoAgent.dll`。发布流程必须先把代理放进程序目录，再用同一份 `.iss` 调用 `ISCC.exe` 重新编译；NSH 文档对“签名 exe 后重新编译 .iss”也是同一流程。

## 2. 产物

`scripts/build-installer.ps1` 对生成的 `.iss` 做锚点补丁（详见 [app-installer.md](../app-installer.md#对生成脚本的兼容补丁)）后编译：

| 产物 | 大小 | SHA-256 |
| --- | ---: | --- |
| `Genshin-Go-Setup-1.0.0.exe` | 18,796,023 B | `abed8a9c39e4c4983eb9cf33e893aa97104fc074776019bceeaafcbc36d1d1a5` |
| `Genshin-Go-Setup-1.0.1.exe`（升级验收用） | 18,796,130 B | `0f69c7e990908680aef29f15a8b9d825c86967bd69fa5e7091be2369086e6077` |
| 便携/更新 zip `Genshin-Go-1.0.0-windows-x86_64.zip` | 24,085,727 B | `1dbb59161593bfec52387ee0ef388db5e2cf4d5f8e6ab1f3701573ceb1f9bafb` |

安装器版本资源：`ProductVersion=1.0.0`（读取时需 `Trim()`，Inno 会补空格）；Inno 不写 `FileVersion`，发布回读只校验 `ProductVersion`。安装后的 `Genshin-Go.exe` 与 `nsh/app.json` 版本为 `1.0.0`，与 `nsh.json` 一致。

1.0.1 验收包只改 `nsh/app.json` 与 `nsh/assets/nsh-updater.json` 的版本并加入 `issue-189-1.0.1.txt` 标记；1.0.2 更新包再加 `issue-189-1.0.2.txt`，用来证明替换来自构造包。

## 3. 实机行为矩阵（46 项全部通过）

脚本使用最终 `Genshin-Go-Setup-1.0.0.exe` / `1.0.1.exe`，逐项断言失败即中止。

| 场景 | 结果 |
| --- | --- |
| 静默安装（`/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TASKS="desktopicon" /DIR="..."`） | 退出码 0；`Genshin-Go.exe`、`nsh/`、`GenshinGoAgent/`、`unins000.exe/.dat`、`dxcompiler.dll` 全部就位；`Genshin-Go.exe` 与代理的 SHA-256 与打包目录一致 |
| 快捷方式 | 开始菜单 `Genshin-Go.lnk` 创建；`/TASKS="desktopicon"` 时桌面快捷方式创建；默认（不带该参数）不创建 |
| 应用和功能 | `HKCU\...\Uninstall\com.example.genshingo_is1` 存在；`DisplayVersion=1.0.0`、`InstallLocation` 指向安装目录、`QuietUninstallString` 指向 `unins000.exe`；无 `HKCU\...\Run` 自启项 |
| 覆盖升级 | 1.0.0 → 1.0.1：退出码 0；`nsh/app.json` 与 `DisplayVersion` 变为 1.0.1；`nsh/` 与 `GenshinGoAgent/` 中人为放入的旧文件被清理；用户数据标记、快捷方式与卸载器保留 |
| 应用内更新 | 安装版 `--internal-update-apply 999999 <zip>` helper 退出码 0；`nsh/app.json` 变为 1.0.2、标记文件出现；`unins000.exe/.dat`、卸载项与开始菜单项仍在 |
| 默认卸载 | 退出码 0；程序目录整体消失（含应用内更新新增、原安装日志未记录的标记文件）；开始菜单项与卸载项删除；数据目录与标记保留 |
| `/DELETEUSERDATA=1` 静默卸载 | 退出码 0；程序目录与 `GENSHIN_GO_DATA_DIR` 指向的数据目录都删除 |
| 运行中安装 | 应用运行 8 秒后执行静默安装：退出码 **2**；`Genshin-Go.exe` 哈希未变化；应用进程仍在 |
| 运行中卸载 | 应用运行 8 秒后执行静默卸载：退出码 **1**（非零）；程序目录、卸载项、开始菜单项与进程都保留；退出应用后再次卸载成功 |
| 默认位置安装 | 未提权会话（`IsInRole(Administrator)=False`）静默安装到 `%LOCALAPPDATA%\Programs\Genshin-Go`；卸载后目录删除，真实 `%LOCALAPPDATA%\Genshin-Go` 未被触碰 |

GUI（UIA 驱动）：

- 安装器窗口标题为中文 `安装 - Genshin-Go 1.0.0`（仓库内置 `installer/ChineseSimplified.isl`）。
- 卸载确认后弹出数据询问：“程序文件将被删除，用户数据默认保留：`<数据目录>` 是否同时删除本地数据？此操作不可撤销。” 默认“否”。
  - 选“否”：程序目录删除，数据目录与标记保留。
  - 选“是”：程序目录与数据目录都删除。
- 在卸载确认页选“否”（取消卸载）：主 exe、程序目录、卸载项与快捷方式都保留（`InitializeUninstall` 只以写方式探测占用，不删除文件）。

## 4. 与 #188 的差异（已接受）

| 项 | #188 NSIS | 现在（Inno Setup） |
| --- | --- | --- |
| 静默参数 | `/S`、`/DESKTOPSHORTCUT=1`、`/D` | `/VERYSILENT`、`/TASKS="desktopicon"`、`/DIR=` |
| 运行中安装 | 退出码 2，不写入 | 退出码 2，不写入（补丁探测主 exe） |
| 运行中卸载 | 退出码 3，保留全部 | 非零（实测 1），保留全部（补丁探测主 exe） |
| 卸载数据 | 勾选页 + 二次确认 | GUI 询问（默认否）；静默 `/DELETEUSERDATA=1` |
| 卸载器 | 手写 `unins000.exe` | Inno 生成 `unins000.exe/.dat` |
| 卸载范围 | 手写 `RMDir /r` 整个目录 | 补丁 `[UninstallDelete] {app}` 整个目录 |
| 版本资源 | `ProductVersion` + `FileVersion` | 仅 `ProductVersion`（Inno 不写 FileVersion） |
| 卸载项 | Publisher、URLInfoAbout 等 | Inno 标准项，无 Publisher/URL |
| 安装器界面 | MUI2 中文自绘 | Inno 中文标准界面 |

`CloseApplications=force` 保留在生成的脚本里，但补丁的 `PrepareToInstall` 会在 Inno 关闭应用之前先拒绝运行中的静默安装，因此该设置在安装侧不会生效；卸载侧 Inno 本就不使用 Restart Manager。

## 5. `nsh.json` id 占位符风险（本票不改）

`id` 仍为 `com.example.genshingo`，`nsh package` 会警告。它被用作 Inno `AppId`（卸载项键 `com.example.genshingo_is1`）、开始菜单 AppUserModelID、单实例互斥量、自启值、NSH 应用存储目录与更新器身份。改 id 会使已安装用户出现旧卸载项孤儿、丢失升级身份并改变数据/更新根；与其他使用同一占位 id 的构建还会互相影响单实例、自启、安装器身份与存储。完整影响面与后续切换条件写在 [app-installer.md](../app-installer.md#nshjson-的-id-占位符风险记录本票不改)；本票不修改 id。

## 6. 剩余

- GitHub Actions 的 `App release` 尚未在本次改动后实际跑过；合并后首次发布会验证 Inno 安装、安装器冒烟、上传与回读。
- 未做 Authenticode 签名，SmartScreen 提示按文档为预期行为。
