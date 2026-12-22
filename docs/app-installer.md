# Windows 安装器（Setup，按用户安装）

本文描述 Genshin-Go 的 Windows 安装器：安装形态、构建方式、静默参数、升级与卸载行为，以及安装版下的应用内更新结论。
启动器本体的更新发布、`latest.json` 清单格式与未签名风险见 [app-update.md](app-update.md)；本安装器不改变更新逻辑与清单语义。

安装器由 `nsh package --target windows` 生成的 Inno Setup 脚本编译，不再手写 `.nsi`。实测版本、命令与行为证据见 [validation/issue-189.md](validation/issue-189.md)。

## 形式取舍：NSH 内置 Inno Setup（采用）

#188 首版是手写 NSIS（`installer/Genshin-Go.nsi`）。实测 NSH 0.9.0 起，`nsh package --target windows` 会写出 `Genshin-Go.iss`，并在装有 Inno Setup 6 时编译出 `Genshin-Go-setup.exe`，因此 #188 改用内置安装器；升级到 NSH 0.10.1 后继续沿用并在 #255 复验：

| | **Inno Setup（采用）** | NSIS（#188 旧版，已移除） |
| --- | --- | --- |
| 来源 | `nsh package` 生成，随 NSH 升级 | 仓库内手写脚本，需要自己维护页面、注册表与卸载逻辑 |
| 工具链 | Inno Setup 6（CI 固定 6.7.3） | NSIS 3.13.0 |
| 按用户安装 | `PrivilegesRequired=lowest`，装到 `%LOCALAPPDATA%\Programs\Genshin-Go`，无 UAC | `RequestExecutionLevel user` + `$LOCALAPPDATA` |
| 快捷方式 | 开始菜单始终创建；桌面快捷方式默认不勾选 | 同左 |
| 静默参数 | Inno 约定（`/VERYSILENT`、`/TASKS`、`/DIR`） | NSIS 约定（`/S`、`/DESKTOPSHORTCUT`、`/D`） |
| 体积 | 单文件 setup，LZMA2 | 单文件 setup，LZMA |
| 安装器界面 | Inno 标准界面；仓库内置简体中文翻译 | 自绘 MUI2 中文界面 |

改用内置安装器的收益是安装流程、升级与卸载框架由 NSH 维护，仓库不再保留 300 行 NSIS 脚本；代价是界面与卸载页由 Inno 提供，安装器细节随 NSH 模板变化。

### 对生成脚本的兼容补丁

`nsh package` 在 `scripts/build-agent.ps1` 之前生成 setup，因此 NSH 自带的 `Genshin-Go-setup.exe` 不含 `GenshinGoAgent/`。发布流程必须先把代理放进程序目录，再用同一份 `.iss` 重新编译（NSH 文档对签名后的重编译也是同样流程）。

此外 `scripts/build-installer.ps1` 对生成的 `.iss` 做五处有锚点、可失败的兼容补丁，保留 #188 已验证的行为：

1. `[InstallDelete]` 同时清理 `{app}\GenshinGoAgent`，升级时整体替换 `nsh/` 与代理目录，避免旧文件残留。
2. `PrepareToInstall` 探测已安装的 `Genshin-Go.exe` 是否被占用：静默安装以退出码 2 中止，GUI 提示先退出应用。
3. `InitializeUninstall` 以写方式打开主 exe 探测运行中实例（不修改文件）：运行中时静默卸载以非零退出码中止，GUI 提示先退出应用。
4. 卸载时删除整个 `{app}` 目录（包括应用内更新新增、原安装日志未记录的文件）；数据目录默认保留，`/DELETEUSERDATA=1` 或 GUI 询问确认后才删除。
5. 加入仓库内置的 Inno Setup 简体中文语言文件（`installer/ChineseSimplified.isl`），安装器与卸载器界面为中文。

补丁依赖的锚点缺失时构建直接失败，不会静默发布行为不同的安装器。

## 安装形态

- **安装目录**：`%LOCALAPPDATA%\Programs\Genshin-Go`，固定且不显示目录选择页。
- **不要求管理员**：`PrivilegesRequired=lowest`，安装器只写 `HKCU`，不弹 UAC。
- **目录结构与便携 zip 相同**：`Genshin-Go.exe`、`nsh/`（含 QuickJS 字节码包 `bundle.nshc`、`app.json`、`assets/nsh-updater.json` 与 `icon.ico`）、`GenshinGoAgent/GenshinGoAgent.dll`，外加卸载器 `unins000.exe` / `unins000.dat`。
- **快捷方式**：始终创建开始菜单项 `Genshin-Go.lnk`；桌面快捷方式默认不勾选，安装选项中可显式勾选。
- **不写开机自启**：启动项仍由应用内设置管理。
- **用户数据目录**：`%LOCALAPPDATA%\Genshin-Go`（应用也接受绝对路径 `GENSHIN_GO_DATA_DIR`）。安装、覆盖升级、默认卸载都不改动它。
- **应用和功能**：写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\com.example.genshingo_is1`，含 `DisplayName`、`DisplayVersion`（`nsh.json` 的 semver）、`DisplayIcon`、`InstallLocation`、`UninstallString`、`QuietUninstallString`、EstimatedSize；`NoModify` / `NoRepair` 为 1。Inno 不写 Publisher/URL 项。

卸载项键名带当前应用 id（`com.example.genshingo_is1`），id 的风险与影响面见下文。

安装目录名必须是 `Genshin-Go`：发布包只有单一根目录 `Genshin-Go/`，应用内更新会用该根名与当前应用目录名比对。不要用 `/DIR` 把安装目录改成别的名字；自动化验收若需要隔离目录，请让路径最后一段仍是 `Genshin-Go`。

## 版本号

`nsh.json` 的 `version` / `build` 仍是单一事实源（见 [app-update.md](app-update.md#版本号单一事实源)）。当前应用版本统一为固定前缀 `1.1.0` 的日期版本：稳定版 `1.1.0-YYYYMMDD`（同日重跑 `.2`、`.3` …），体验版 `1.1.0-YYYYMMDD.N`；规则与 SemVer 顺序见 [app-update.md](app-update.md#统一应用版本号规则)。

- `nsh package` 把 `version` 写进生成的 `.iss`（`AppVersion` / `AppVerName`）与 `nsh/app.json`；安装器的 `ProductVersion` 与关于页版本相同，完整保留日期版本的 `-YYYYMMDD` / `.N` 后缀。
- `scripts/build-installer.ps1` 默认从 `nsh.json` 读取版本，并断言 `.iss` 的 `AppId` / `AppVersion`、包内 `nsh/app.json` 与 `nsh/assets/nsh-updater.json` 的 id/version 与之一致；`1.1.0-YYYYMMDD` 与 `1.1.0-YYYYMMDD.N` 均可正常解析、命名 `Genshin-Go-Setup-<version>.exe` 并回读 `ProductVersion`。
- Inno 生成的 setup 的 `ProductVersion` 会按固定宽度补空格，读取时先 `Trim()`；它没有 `FileVersion` 资源（NSIS 版本才有），发布回读只校验 `ProductVersion`。

## 构建

### 依赖

1. NSH 0.10.1（`nsh package --target windows`）。
2. 游戏内代理：`scripts/build-agent.ps1 -Release`。
3. **Inno Setup 6.7.3**，二选一，固定版本：
   - winget：`winget install --id JRSoftware.InnoSetup --version 6.7.3 --scope user`（安装到 `%LOCALAPPDATA%\Programs\Inno Setup 6`）。
   - 官方安装器：`https://github.com/jrsoftware/issrc/releases/download/is-6_7_3/innosetup-6.7.3.exe`
     （10,592,232 字节，SHA-256 `9C73C3BAE7ED48D44112A0F48E66742C00090BDB5BEF71D9D3C056C66E97B732`），
     静默安装后把 `ISCC.exe` 的路径传给 `-IsccPath`。
4. 仓库内的 `installer/ChineseSimplified.isl`（Inno Setup 官方源码树的中文翻译，21,099 B，SHA-256 `BF0751FA176569C6FAA2F6E17ED2734617BEF325D5CC06EAE030FDD0258EE778`），由构建脚本复制到 `.iss` 旁并引用；不联网获取。

构建脚本不联网、不下载工具；找不到 `ISCC.exe` 时直接报错并列出上面两种安装方式。查找顺序：`-IsccPath`、`INNO_SETUP_PATH`、`Inno Setup 6_is1` 卸载项、`%LOCALAPPDATA%\Programs\Inno Setup 6`、`%ProgramFiles%\Inno Setup 6`。

### 命令

```powershell
# 1. 生成程序目录、便携 zip 与 nsh 的 .iss（正式 TSX 入口；发布需与 nightly 相同
#    的 opt-level=s / fat LTO / codegen-units=1 / strip=symbols 环境变量）
nsh package App.tsx --target windows -o <临时目录>/out

# 2. 把游戏内代理放进程序目录（nsh 自带的 setup 在这之前生成，不含代理）
./scripts/build-agent.ps1 -Release -Destination <临时目录>/out/Genshin-Go

# 3. 用同一份 .iss 重新编译安装器与校验和
./scripts/build-installer.ps1 `
  -AppDir <临时目录>/out `
  -IssPath <临时目录>/out/Genshin-Go.iss `
  -OutputPath <临时目录>/Genshin-Go-Setup-1.1.0-20261223.exe `
  -ChecksumPath <临时目录>/Genshin-Go-Setup-1.1.0-20261223.exe.sha256
```

同一命令也支持体验版 `1.1.0-YYYYMMDD.N`（例如 `-OutputPath <临时目录>/Genshin-Go-Setup-1.1.0-20261223.1.exe`）。`-AppDir` 既接受 `Genshin-Go/` 本身，也接受包含它的 `nsh package` 输出根目录。脚本会：

1. 校验程序目录含主程序 `Genshin-Go.exe`、字节码包 `nsh/bundle.nshc`、元数据 `nsh/app.json` / `nsh/assets/nsh-updater.json`、图标 `nsh/icon.ico` 与游戏内代理 `GenshinGoAgent/GenshinGoAgent.dll`（条目清单与 `scripts/package-layout.ps1` 共用）。
2. 校验 `nsh.json`、`app.json`、`nsh-updater.json`、`.iss` 的 id/version 一致，并拒绝缺少补丁锚点的旧脚本。
3. 生成带兼容补丁的临时 `.iss`（与中文语言文件同目录），调用 `ISCC.exe` 编译，完成后删除临时文件。
4. 回读产物 `ProductVersion`，断言体积大于 1 MiB，输出 SHA-256 与 sha256sum 格式的校验和文件。

产物固定命名 `Genshin-Go-Setup-<version>.exe`；`.sha256` 内容形如 `<64 位小写十六进制>  Genshin-Go-Setup-<version>.exe`。

### 可复现性

同一份程序目录、同一 `nsh.json` 版本、同一 Inno Setup 6.7.3 与同一语言文件，按上面的命令得到相同的安装内容、相同的 `ProductVersion` 与相同的发布资产命名；CI 跑的是同一脚本与同一 Inno Setup 版本。Inno 会在 PE 头与卸载器中写入时间戳，因此**不承诺安装器字节级一致**；可核验的复现点是版本资源、文件清单、体积与 SHA-256 记录。

## 发布

`.github/workflows/app-release.yml` 在打包 zip 之后：

1. 下载并校验固定版本的 `innosetup-6.7.3.exe`，静默安装，断言 `ISCC.exe` 存在且版本为 6.7.3。
2. 用同一份 `app-package/Genshin-Go`（已含代理）和 `Genshin-Go.iss` 运行 `scripts/build-installer.ps1`，生成 `Genshin-Go-Setup-<version>.exe` 与 `.sha256`。
3. 冒烟：静默安装到临时目录，断言主程序、`nsh/bundle.nshc`、`nsh/app.json`、`nsh/assets/nsh-updater.json`、`nsh/icon.ico`、`GenshinGoAgent/GenshinGoAgent.dll` 与卸载器存在，再静默卸载并断言目录消失。
4. 与 `latest.json`、便携 zip 一起上传到 `app`（稳定）或 `app-beta`（体验）固定标签，`--clobber` 覆盖同名资产。
5. 回读安装器与 `.sha256`，比对哈希、体积与 `ProductVersion`；`latest.json` 仍只指向便携 zip，其 schema、URL 与校验规则不变，应用内更新继续下载 zip。

安装器与 zip 都未做 Authenticode 签名。`setup.exe` 首次运行可能出现 SmartScreen“Windows 已保护你的电脑”，选择“更多信息 → 仍要运行”即可；`.sha256` 只能验证下载完整性，不能证明发布者身份。

## 安装、升级与卸载

| 行为 | 结果 |
| --- | --- |
| 全新安装 | 写入 `%LOCALAPPDATA%\Programs\Genshin-Go`、开始菜单项、卸载项；桌面快捷方式按勾选；不启动自启项 |
| 覆盖安装 / 升级 | 相同目录原地覆盖；`nsh/` 与 `GenshinGoAgent/` 先清理再写入，避免旧版本残留；用户数据、设置与 `%LOCALAPPDATA%\Genshin-Go` 不变；卸载项版本更新 |
| 应用运行中安装 | 安装前探测主 exe 是否被占用；GUI 提示“请退出后重试”，静默模式退出码 2 且不写入 |
| 默认卸载 | 删除快捷方式、整个程序目录与 `HKCU` 卸载项；**保留** `%LOCALAPPDATA%\Genshin-Go` |
| 卸载时删除本地数据 | GUI 卸载会询问“是否同时删除本地数据”，默认“否”；静默卸载传 `/DELETEUSERDATA=1` 才删除（不再二次确认，属显式自动化操作） |
| 应用运行中卸载 | 卸载前以写方式打开主 exe 探测占用（不修改文件）；运行中时 GUI 提示先退出，静默模式以非零退出码中止并保留目录与卸载项 |
| 静默卸载 | `/VERYSILENT` 默认保留数据；`/VERYSILENT /DELETEUSERDATA=1` 删除数据 |

Inno 卸载器与 NSIS 一样会把自身复制到 `%TEMP%\is-*-uninstall.tmp` 后重新执行，启动它的进程可能先返回，因此自动化验收不能用卸载器的退出码单独判断完成：请轮询程序目录是否消失（或数据目录是否删除），并给 60 秒级超时。

静默参数（Inno 约定）：

```powershell
# 安装到固定目录（/DIR= 建议加引号）
Genshin-Go-Setup-1.1.0-20261223.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART

# 验收用：安装到隔离目录（最后一段仍须是 Genshin-Go），并创建桌面快捷方式
Genshin-Go-Setup-1.1.0-20261223.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART `
  /TASKS="desktopicon" /DIR="C:\temp\issue-189\Programs\Genshin-Go"

# 卸载，保留用户数据
"%LOCALAPPDATA%\Programs\Genshin-Go\unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART

# 卸载并删除用户数据
"%LOCALAPPDATA%\Programs\Genshin-Go\unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DELETEUSERDATA=1
```

卸载器读取 `GENSHIN_GO_DATA_DIR`（绝对路径）作为“本地数据”目标，与应用的解析顺序一致；变量不存在或不是绝对路径时用 `%LOCALAPPDATA%\Genshin-Go`。验收时用临时目录即可避免触碰真实用户数据。

`QuietUninstallString` 由 Inno 写成 `unins000.exe /SILENT`（显示进度界面）；自动化请显式传 `/VERYSILENT`。

## 安装版下的应用内更新（核实结论）

**结论：安装版下 `--internal-update-apply` 可用，无需额外改动更新逻辑。**

- 更新器（`crates/workbench/src/app_update/install.rs`）用 `nsh/app.json` 与 `nsh/assets/nsh-updater.json` 识别当前安装，`Installation::current` 只看运行 exe 所在的目录及其 `nsh/`，安装版与便携版结构相同。
- `can_install()` 在应用目录的父目录（`%LOCALAPPDATA%\Programs`）创建探针目录；按用户安装的目录可写，探针成功，不需要提权，也不会弹 UAC。
- 退出后 helper 的 `stage/finish` 在应用目录旁解压并按条目替换 `%LOCALAPPDATA%\Programs\Genshin-Go` 里的内容，与替换便携目录完全一致。
- 替换会清理不属于新包的条目，但 `nsh-updater` 0.10.1（0.9.0 起行为一致）会保留“安装器自有文件”：文件名为 `unins` + 三位数字 + `.exe/.dat/.msg` 的条目在新包中不存在时留在原地。Inno Setup 的卸载器正好是 `unins000.exe` / `unins000.dat`，因此一次应用内更新不会删掉卸载器或卸载项。
- 安装器卸载时额外删除整个 `{app}` 目录，因此应用内更新新增的文件不会在卸载后残留。
- 安装目录名必须是 `Genshin-Go`，否则更新包的单根目录审计会拒绝安装；应用目录里也不要放个人文件，更新会删除不属于新包的内容（安装器自有文件除外）。

实测证据（临时安装目录、临时数据目录、真实 setup.exe 与真实更新包）见 [validation/issue-189.md](validation/issue-189.md)：安装 → 应用内更新替换 → 卸载器仍在且可卸载；默认卸载保留数据，`/DELETEUSERDATA=1` 才删除。

## 体积

| 产物 | 体积（1.0.0 TSX 实测） |
| --- | --- |
| 便携 zip `Genshin-Go-1.0.0-windows-x86_64.zip` | 30,046,385 B（28.65 MiB） |
| 安装器 `Genshin-Go-Setup-1.0.0.exe` | 22,730,728 B（21.68 MiB），约为 zip 的 75.7% |

两者装的是同一份程序目录（解压后约 66,557,682 B，含 `dxcompiler.dll` 与 `nsh/bundle.nshc` 等 TSX 文件），Inno Setup 用 LZMA2 固实压缩，压缩率高于 zip；安装器自身 stub 与卸载器合计约 4.6 MB。验收时逐文件比对了安装后的 `Genshin-Go.exe`、`nsh/bundle.nshc`、`nsh/app.json`、`nsh/assets/nsh-updater.json`、`nsh/icon.ico`、`GenshinGoAgent/GenshinGoAgent.dll` 与 `dxcompiler.dll`，主程序/字节码/代理的 SHA-256 与打包目录一致；用户数据不计入安装器体积。详见 [validation/issue-245.md](validation/issue-245.md)。#189 中纯 Rust 版本的旧体积记录保留在 [validation/issue-189.md](validation/issue-189.md) 供对比。

## `nsh.json` 的 id 占位符（风险记录，本票不改）

`nsh.json` 的 `id` 仍是 `com.example.genshingo`。`nsh package` 会警告占位 id，但它同时被用作安装与运行身份：

- **安装器 AppId**：Inno 的卸载项键名是 `com.example.genshingo_is1`，升级与卸载依赖同一个 AppId。改 id 后，已安装用户会出现旧 id 的孤儿“应用和功能”条目，安装器也不再把它当作同一次升级。
- **开始菜单 AppUserModelID**：快捷方式与通知按 id 标识；改 id 会改变任务栏分组与通知归属。
- **单实例与自启键**：运行时单实例互斥量、`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的自启值按 id 命名；改 id 会让旧自启项失效或需要迁移。
- **应用数据与更新身份**：NSH 的应用存储目录、`nsh/assets/nsh-updater.json` 与更新器使用的 id 同源；改 id 会改变数据根与更新目标身份，需要桥接旧目录/旧清单。
- **占位 id 冲突**：与其他仍使用 `com.example.genshingo` 的构建（例如本机开发版）共享同一 id 时，单实例、自启项、安装器 AppId 与存储都会互相影响；同 id 的两个不同版本会被 Inno 视为同一产品的升级。

本票只记录风险，不修改 id。若要改 id，应单独评估：保留 `Genshin-Go` 安装目录以就地升级、清理旧 AppId 的卸载项/自启值、迁移或重新绑定数据目录，并同步 `nsh.json`、`nsh/app.json`、`nsh-updater.json` 与发布清单。

## 已知边界

- 不做 Authenticode 签名、MSIX/商店分发、ARM64、多语言安装界面（固定简体中文）、安装器自身自动更新（见 Issue 的 Out of scope）。
- 安装位置固定；要换位置请卸载后重装（默认保留用户数据），不支持移动已安装目录。
- 只写 `HKCU`，因此不会出现在“所有用户”的安装列表；同一台机器的其他 Windows 用户可以各自安装。
- Inno 不写 `Publisher` / `URLInfoAbout`；卸载项只有名称、版本、图标与卸载命令。
- 卸载器不会删除应用目录之外的 `updates/rollback` 等数据，除非选择删除本地数据。
