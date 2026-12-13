# Windows 安装器（Setup，按用户安装）

本文描述 Genshin-Go 的 Windows 安装器：安装形态、构建方式、静默参数、升级与卸载行为，以及安装版下的应用内更新结论。
启动器本体的更新发布、`latest.json` 清单格式与未签名风险见 [app-update.md](app-update.md)；本安装器不改变更新逻辑与清单语义。

## 形式取舍：NSIS 还是 WiX

| | **NSIS（采用）** | WiX / MSI（未采用） |
| --- | --- | --- |
| 工具链 | 单个 `makensis.exe`；CI 用 Chocolatey 固定版本 | 需要 WiX 工具链（candle/light、.NET），CI 与本地都要额外准备 |
| 脚本 | 纯文本 `.nsi`，按页与 Section 可审阅 | XML 源 + 组件 / Feature 树，首版没有企业分发需求 |
| 体积 | 单文件 `setup.exe`，LZMA 固实压缩；stub 只有几十 KB | MSI + CAB，通常更大，且需要 Windows Installer 服务 |
| 按用户安装 | `RequestExecutionLevel user` + `$LOCALAPPDATA`，天然无 UAC | 需要正确设置 `InstallScope="perUser"`，否则容易误写 HKLM |
| 静默 | `/S` | `/quiet` |
| 升级 / 卸载 | 覆盖安装 + `HKCU` 卸载项，脚本完全可控 | MSI 的升级/修复语义更强，但首版用不到 |
| 与现有更新器 | `nsh-updater` 已按文件名保留安装器自有文件，NSIS 只需遵守命名约定 | Inno 之外没有既有约定 |

选择 NSIS 的理由：首版只需要“按用户、无提权、单 exe、可静默、可卸载”，NSIS 用一份可审阅脚本就能覆盖，CI 只需一个固定版本的 Chocolatey 包；WiX 的组件/Feature/升级链带来的是企业部署能力，与当前“应用内更新为主”的模型重复。代价是 NSIS 脚本的版本资源与安装器自有文件命名要自己负责（本文第 4、6 节），没有 MSI 的修复/事务语义。

## 安装形态

- **安装目录**：`%LOCALAPPDATA%\Programs\Genshin-Go`，固定且不显示目录选择页。
- **不要求管理员**：安装器与卸载器都是 `RequestExecutionLevel user`，不弹 UAC；安装器只写 `HKCU`。
- **目录结构与便携 zip 相同**：`Genshin-Go.exe`、`nsh/`（含 `app.json` 与 `assets/nsh-updater.json`）、`GenshinGoAgent/GenshinGoAgent.dll`，外加卸载器 `unins000.exe`。
- **快捷方式**：始终创建开始菜单项 `Genshin-Go.lnk`；桌面快捷方式默认不勾选，安装选项中可显式勾选。
- **不写开机自启**：启动项仍由应用内设置管理。
- **用户数据目录**：`%LOCALAPPDATA%\Genshin-Go`（应用也接受绝对路径 `GENSHIN_GO_DATA_DIR`）。安装、覆盖升级、默认卸载都不改动它。
- **应用和功能**：写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Genshin-Go`，含 `DisplayName`、`DisplayVersion`（`nsh.json` 的 semver）、`Publisher`、`DisplayIcon`、`InstallLocation`、`UninstallString`、`QuietUninstallString`、EstimatedSize；`NoModify` / `NoRepair` 为 1。

安装目录名必须是 `Genshin-Go`：发布包只有单一根目录 `Genshin-Go/`，应用内更新会用该根名与当前应用目录名比对。不要用 `/D` 把安装目录改成别的名字；自动化验收若需要隔离目录，请让路径最后一段仍是 `Genshin-Go`。

## 版本号

`nsh.json` 的 `version` / `build` 仍是单一事实源（见 [app-update.md](app-update.md#版本号单一事实源)）：

- `scripts/build-installer.ps1` 默认从 `nsh.json` 读取版本与 build；`-Version` / `-Build` 只用于闭环验收。
- 构建前断言包内 `nsh/app.json` 的 `id` 与 `version` 和 `nsh.json` 一致，因此**安装器的 `DisplayVersion`、exe 的 `ProductVersion` 与关于页版本相同**。
- exe 版本资源写 `ProductVersion=<semver>`、`FileVersion=<major.minor.patch.build>`（第四段是 build，范围 1–65535）。

## 构建

### 依赖

1. NSH 0.9.0（`nsh package --target windows`）。
2. 游戏内代理：`scripts/build-agent.ps1 -Release`。
3. **NSIS 3.13.0**，二选一，固定版本：
   - Chocolatey：`choco install nsis --version=3.13.0 --no-progress -y`（安装到 `C:\Program Files (x86)\NSIS`）。
   - 官方 zip：`https://downloads.sourceforge.net/project/nsis/NSIS%203/3.13/nsis-3.13.zip`
     （2,363,925 字节，SHA-256 `A6962E059BB512A751911CC5015BF5FDE991C3EAFADDFB6DEE0D6AD4DA3B68AD`），解压后用 `-NsisPath` 指向 `nsis-3.13\makensis.exe`。

构建脚本不联网、不下载工具；找不到 `makensis.exe` 时直接报错并列出上面两种安装方式。查找顺序：`-NsisPath`、`NSIS_PATH`、注册表 `NSIS\InstallDir`、`%ProgramFiles(x86)%\NSIS`、`%ProgramFiles%\NSIS`、`%LOCALAPPDATA%\Programs\nsis`。

### 命令

```powershell
# 1. 生成与便携 zip 相同的程序目录
./scripts/package-nightly.ps1 -ZipPath <临时目录>/Genshin-Go-1.0.0-windows-x86_64.zip
Expand-Archive -LiteralPath <临时目录>/Genshin-Go-1.0.0-windows-x86_64.zip -DestinationPath <临时目录>/out

# 2. 生成安装器与校验和
./scripts/build-installer.ps1 `
  -AppDir <临时目录>/out/Genshin-Go `
  -OutputPath <临时目录>/Genshin-Go-Setup-1.0.0.exe `
  -ChecksumPath <临时目录>/Genshin-Go-Setup-1.0.0.exe.sha256
```

`-AppDir` 既接受 `Genshin-Go/` 本身，也接受包含它的 `nsh package` 输出根目录。脚本会：

1. 校验程序目录含 `Genshin-Go.exe`、`nsh/app.json`、`nsh/assets/nsh-updater.json`、`GenshinGoAgent/GenshinGoAgent.dll`。
2. 校验 `nsh.json`、`app.json` 的 id/version 一致，并把版本写进 exe 版本资源。
3. 用 `installer/Genshin-Go.nsi` 与 `docs/design/icons/app-icon.ico` 调用 `makensis /INPUTCHARSET UTF8`。
4. 回读产物 `ProductVersion` / `FileVersion`，断言体积大于 1 MiB，输出 SHA-256 与 sha256sum 格式的校验和文件。

产物固定命名 `Genshin-Go-Setup-<version>.exe`；`.sha256` 内容形如 `<64 位小写十六进制>  Genshin-Go-Setup-<version>.exe`。

### 可复现性

同一份程序目录、同一 `nsh.json` 版本与同一 NSIS 3.13.0，按上面的命令得到相同的安装内容、相同的 exe 版本资源与相同的发布资产命名；CI 跑的是同一脚本与同一 NSIS 版本。NSIS 会在 PE 头与卸载器中写入时间戳，因此**不承诺安装器字节级一致**；可核验的复现点是版本资源、文件清单、体积与 SHA-256 记录。

## 发布

`.github/workflows/app-release.yml` 在打包 zip 之后：

1. `choco install nsis --version=3.13.0`，确认 `C:\Program Files (x86)\NSIS\makensis.exe -VERSION`。
2. 用同一份 `app-package/Genshin-Go` 运行 `scripts/build-installer.ps1`，生成 `Genshin-Go-Setup-<version>.exe` 与 `.sha256`。
3. 与 `latest.json`、便携 zip 一起上传到 `app`（稳定）或 `app-beta`（体验）固定标签，`--clobber` 覆盖同名资产。
4. 回读安装器与 `.sha256`，比对哈希、体积与 `ProductVersion`；`latest.json` 仍只指向便携 zip，其 schema、URL 与校验规则不变，应用内更新继续下载 zip。

安装器与 zip 都未做 Authenticode 签名。`setup.exe` 首次运行可能出现 SmartScreen“Windows 已保护你的电脑”，选择“更多信息 → 仍要运行”即可；`.sha256` 只能验证下载完整性，不能证明发布者身份。

## 安装、升级与卸载

| 行为 | 结果 |
| --- | --- |
| 全新安装 | 写入 `%LOCALAPPDATA%\Programs\Genshin-Go`、开始菜单项、卸载项；桌面快捷方式按勾选；不启动自启项 |
| 覆盖安装 / 升级 | 相同目录原地覆盖；`nsh/` 与 `GenshinGoAgent/` 先清理再写入，避免旧版本残留；用户数据、设置与 `%LOCALAPPDATA%\Genshin-Go` 不变；卸载项版本更新 |
| 应用运行中安装 | 安装前探测主 exe 是否被占用；GUI 弹“请退出后重试”，静默模式退出码 2 且不写入 |
| 默认卸载 | 删除快捷方式、程序文件与 `HKCU` 卸载项；**保留** `%LOCALAPPDATA%\Genshin-Go` |
| 勾选“同时删除本地数据” | 先二次确认，再删除用户数据目录；取消勾选则保留 |
| 应用运行中卸载 | 卸载器先尝试删除主 exe（Windows 会拒绝删除正在映射的镜像）；GUI 弹重试提示，静默模式立即中止并保留目录 |
| 静默卸载 | `/S` 默认保留数据；`/S /DELETEUSERDATA=1` 删除数据（不弹二次确认，属显式自动化操作） |

NSIS 卸载器会把自身复制到 `%TEMP%\~nsu*.tmp` 后重新执行，启动它的进程会先返回，因此自动化验收不能用卸载器的退出码判断完成：请轮询程序目录是否消失（或数据目录是否删除），并给 60 秒级超时。安装器本身是普通进程，`/S` 的退出码可信。

静默参数（NSIS 约定）：

```powershell
# 安装到固定目录（/D 必须是最后一个参数，且不接受引号包裹）
Genshin-Go-Setup-1.0.0.exe /S

# 验收用：安装到隔离目录（最后一段仍须是 Genshin-Go），并创建桌面快捷方式
Genshin-Go-Setup-1.0.0.exe /S /DESKTOPSHORTCUT=1 /D=C:\temp\issue-188\Programs\Genshin-Go

# 卸载，保留用户数据
"%LOCALAPPDATA%\Programs\Genshin-Go\unins000.exe" /S

# 卸载并删除用户数据
"%LOCALAPPDATA%\Programs\Genshin-Go\unins000.exe" /S /DELETEUSERDATA=1
```

卸载器读取 `GENSHIN_GO_DATA_DIR`（绝对路径）作为“本地数据”目标，与应用的解析顺序一致；变量不存在或不是绝对路径时用 `%LOCALAPPDATA%\Genshin-Go`。验收时用临时目录即可避免触碰真实用户数据。

## 安装版下的应用内更新（核实结论）

**结论：安装版下 `--internal-update-apply` 可用，无需额外改动更新逻辑。**

- 更新器（`crates/workbench/src/app_update/install.rs`）用 `nsh/app.json` 与 `nsh/assets/nsh-updater.json` 识别当前安装，`Installation::current` 只看运行 exe 所在的目录及其 `nsh/`，安装版与便携版结构相同。
- `can_install()` 在应用目录的父目录（`%LOCALAPPDATA%\Programs`）创建探针目录；按用户安装的目录可写，探针成功，不需要提权，也不会弹 UAC。
- 退出后 helper 的 `stage/finish` 在应用目录旁解压并按条目替换 `%LOCALAPPDATA%\Programs\Genshin-Go` 里的内容，与替换便携目录完全一致。
- 替换会清理不属于新包的条目，但 `nsh-updater` 0.9.0 会保留“安装器自有文件”：文件名为 `unins` + 三位数字 + `.exe/.dat/.msg` 的条目在新包中不存在时留在原地。安装器因此把卸载器命名为 `unins000.exe`——这是刻意的命名约定，不是笔误；改名会让一次应用内更新删掉卸载器、留下失效的“应用和功能”条目。
- 安装目录名必须是 `Genshin-Go`，否则更新包的单根目录审计会拒绝安装；应用目录里也不要放个人文件，更新会删除不属于新包的内容（安装器自有文件除外）。

实测证据（临时安装目录、临时数据目录、真实 setup.exe 与真实更新包）见 [validation/issue-188.md](validation/issue-188.md)：安装 → 应用内更新替换 → 卸载器仍在且卸载项可用；默认卸载保留数据，`/DELETEUSERDATA=1` 才删除。

## 体积

| 产物 | 体积（1.0.0 实测） |
| --- | --- |
| 便携 zip `Genshin-Go-1.0.0-windows-x86_64.zip` | 24,376,386 B（23.25 MiB） |
| 安装器 `Genshin-Go-Setup-1.0.0.exe` | 18,156,745 B（17.32 MiB），约为 zip 的 74.5% |

安装器比 zip 小约 6.2 MiB：两者装的是同一份程序目录（解压后约 53.4 MB），NSIS 用整块 LZMA 固实压缩，压缩率高于 zip；安装器自身 stub 与卸载器合计约 280 KB。验收时还逐文件比对了安装后的 `Genshin-Go.exe`、`nsh/app.json`、`GenshinGoAgent/GenshinGoAgent.dll`、`dxcompiler.dll` 与 zip 内文件，SHA-256 全部一致；用户数据不计入安装器体积。详见 [validation/issue-188.md](validation/issue-188.md)。

## 已知边界

- 不做 Authenticode 签名、MSIX/商店分发、ARM64、多语言安装界面、安装器自身自动更新（见 Issue 的 Out of scope）。
- 安装位置固定；要换位置请卸载后重装（默认保留用户数据），不支持移动已安装目录。
- 只写 `HKCU`，因此不会出现在“所有用户”的安装列表；同一台机器的其他 Windows 用户可以各自安装。
- 卸载器不会删除应用目录之外的 `updates/rollback` 等数据，除非勾选删除本地数据。
