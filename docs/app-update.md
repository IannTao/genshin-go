# 应用更新发布（Genshin-Go 启动器本体）

本文只描述启动器本体的更新发布：版本号、构建产物、固定 Release 标签、`latest.json` 清单格式与未签名风险。
游戏资料包（`genshin-db`）与游戏数据表（`game-data`）仍按各自的发布脚本更新，互不影响。

## 版本号单一事实源

`nsh.json` 的 `version` 与 `build` 是唯一事实源：

- `apps/desktop/Cargo.toml`、`crates/workbench/Cargo.toml` 的 `[package] version` 必须与 `nsh.json` 一致。
- `Cargo.lock` 中 `nsh-app-genshin-go`、`genshin-go-workbench` 的版本同样必须一致。
- `scripts/check-static.ps1` 会校验上述四处；不一致时静态检查直接失败。
- 关于页版本来源由 #159 处理，不在本流水线内。

改版本用：

```powershell
./scripts/set-version.ps1 -Version 1.1.0-20261223 -Build 2
```

脚本会同时改写 `nsh.json`、两个 `Cargo.toml` 与 `Cargo.lock`，并回读确认。需要提交到仓库的版本变更（例如准备下一条稳定版产品线）在本地运行后再提交；`app-release.yml` 只在构建工作区临时改写，构建结束后恢复仓库文件，仓库基线不会因一次发布自动变化。

### 统一应用版本号规则

应用更新发布统一使用固定主版本前缀 `1.1.0` 与 Asia/Shanghai 日期 `YYYYMMDD`，不再递增 `1.0.x` / `1.1.x`：

- **稳定版（`app` 通道）**：`1.1.0-YYYYMMDD`（例如 `1.1.0-20261223`）；同日重跑或热修为 `1.1.0-YYYYMMDD.2`、`.3` …（手动触发留空版本时由 `scripts/semver.ps1` 的 `Get-NextAppStableVersion` 按当日日期自动推导；同日已有基版本时从 `.2` 开始）。
- **体验版（`app-beta` 通道）**：`1.1.0-YYYYMMDD.1`（例如 `1.1.0-20261223.1`）；同日重跑递增为 `.2`、`.3` …。推导取当日、现有 `app` 与 `app-beta` 两个清单中较晚的日期，并在该日期已有最大序号上递增，保证严格高于两个清单版本。
- SemVer 顺序固定为 `1.0.6 < 1.0.7-beta.20261222.1 < 1.1.0-20261223 < 1.1.0-20261223.1 < 1.1.0-20261223.2 < 1.1.0-20261224`，因此同日先发稳定版后再发体验版仍严格更高，次日也自然递增；旧客户端可按 SemVer 直接识别并升级。
- 通道由 `latest.json` 的 `channel` 字段表达，而不是根据版本号中是否含 `-` 猜测；稳定通道同样接受 `1.1.0-YYYYMMDD` 这类带连字符的统一日期版本。

## 通道与固定标签

| 通道 | Release 标签 | 清单地址 |
| --- | --- | --- |
| 稳定版 `stable` | `app` | `https://github.com/IannTao/genshin-go/releases/download/app/latest.json` |
| 体验版 `beta` | `app-beta` | `https://github.com/IannTao/genshin-go/releases/download/app-beta/latest.json` |

- 每次发布覆盖同标签下的 `latest.json`、新的版本 zip 与 `Genshin-Go-Setup-<version>.exe`（`gh release upload --clobber`）；旧版本资产保留在标签里。安装器只是另一种安装方式，不进入 `latest.json`，应用内更新仍下载便携 zip（[安装器说明](app-installer.md)）。
- 自动体验版发布额外写入 `source-commit.txt` 标记资产（仅用于判断 `main` 是否有新提交，不进入 `latest.json`，也不影响客户端）。
- Release 一律用 `gh release create <tag> --latest=false` 创建，保持 `genshin-db` / `game-data` 的 Latest 语义；应用更新不读 `releases/latest`。
- 不使用 workflow artifact：它需要登录、14 天过期、没有稳定 URL。

## 发布步骤

在 GitHub Actions 手动触发 `App release`（`.github/workflows/app-release.yml`）：

| 输入 | 说明 |
| --- | --- |
| `version` | 按统一日期版本规则填写：稳定版 `1.1.0-YYYYMMDD`（同日重跑 `.2`、`.3` …），体验版 `1.1.0-YYYYMMDD.N`；稳定版留空时按 Asia/Shanghai 当日自动推导 `1.1.0-YYYYMMDD`（同日已有版本则自动递增），体验版必须显式提供 |
| `channel` | `stable` 或 `beta` |
| `notes_path` | 仓库内发布说明文件，默认 `docs/release-notes/app-beta.md`；稳定版用 `docs/release-notes/app.md` |
| `source_commit` | 可选；写入 `source-commit.txt` 的提交号，自动体验版发布传入 `main` 的提交 |

流水线依次做：

1. 校验统一日期版本规则（固定前缀 `1.1.0`）：稳定版接受 `1.1.0-YYYYMMDD[.N]`（留空按 Asia/Shanghai 当日自动推导，旧版“禁止包含 `-`”的限制已移除），体验版要求 `1.1.0-YYYYMMDD.N`；发布说明文件必须存在且非空。
2. 下载同通道现有 `latest.json`（404 视为首次发布）并比较版本：新版本必须严格高于同通道现有版本。体验版还必须严格高于稳定通道当前版本，避免体验通道落后于稳定版；稳定版自动推导的版本也必须严格高于现有稳定版清单，非法格式或非递增版本直接拒绝。
3. `scripts/set-version.ps1 -Version <version> -Build <run_number>` 临时同步四处版本。
4. 以正式 TSX 入口 `nsh package App.tsx --target windows`（启用与 nightly 相同的 release 体积优化：`opt-level=s`、`fat` LTO、单 codegen unit、strip symbols）→ `scripts/build-agent.ps1 -Release` → `Compress-Archive` 生成 `Genshin-Go-<version>-windows-x86_64.zip`。
5. `scripts/assert-app-package.ps1` 断言：zip 只有单一根目录 `Genshin-Go/`，没有 `..`、绝对路径、重复条目、符号链接或重解析点，条目数与解压体积有上限，且包内存在
   `Genshin-Go/Genshin-Go.exe`、`Genshin-Go/nsh/bundle.nshc`、`Genshin-Go/nsh/app.json`、`Genshin-Go/nsh/assets/nsh-updater.json`、`Genshin-Go/nsh/icon.ico`、`GenshinGoAgent/GenshinGoAgent.dll`，主程序/字节码/代理/图标均非空；`app.json` 与 `nsh-updater.json` 的 id/version 必须与本次发布一致。
6. `scripts/build-installer.ps1` 用同一份 `Genshin-Go/` 目录与 `nsh package` 生成的 Inno Setup 脚本（Inno Setup 6.7.3）生成 `Genshin-Go-Setup-<version>.exe` 和 sha256sum 格式的 `.sha256`；安装器版本必须等于 `nsh.json` 与包内 `app.json` / `nsh-updater.json` 的版本。
7. `scripts/write-app-manifest.ps1` 计算 zip 的 SHA-256 与字节数，写出 `latest.json`。清单只描述便携 zip，不随安装器改变。
8. 创建或更新固定标签 Release（`--latest=false`），上传 `latest.json`、zip、`Genshin-Go-Setup-<version>.exe` 与其 `.sha256`（`--clobber`）；提供 `source_commit` 时同时写并上传 `source-commit.txt`。
9. **回读**：重新下载 `latest.json`，逐项比对 version/id/channel/published_at/url/sha256/size；再下载 zip 计算 SHA-256 与大小；再下载安装器与 `.sha256`，比对哈希、体积与 ProductVersion；有 `source-commit.txt` 时校验其内容；并确认仓库的 Latest Release 不是该标签。任一不一致即整批失败。
10. 无论成功失败，最后一步用 `git checkout --` 恢复被临时改写的版本文件。

构建前用 `Swatinem/rust-cache@v2`（`shared-key: app-release`）缓存仓库根 `target/`，同时覆盖 `scripts/build-agent.ps1` 的 `target/release` 与 `nsh package` 生成的 `.nsh/rust` 工作区（`target/describe`、`target/runner`）。缓存步骤在版本改写前，只保存依赖 crate；首次发布冷构建并上传缓存，之后同一工具链与 `Cargo.lock` 的发布命中缓存，版本号变化时工作区产物仍由 Cargo 重新编译，不会复用旧版本产物。

发布完成后人工复核：

```powershell
gh release view app -R IannTao/genshin-go
gh release view app-beta -R IannTao/genshin-go
gh release list -R IannTao/genshin-go
```

`genshin-db` 应仍是 Latest。

## 体验版（`app-beta`）自动发布

`.github/workflows/nightly.yml` 每日 03:00 CST（`0 19 * * *`）先解析版本，再通过 `app-release.yml` 的 `workflow_call` 入口复用同一套构建、安装器冒烟、发布与回读流水线；保留 `verify-data-packs` 校验资料包。`workflow_dispatch` 可传 `force=true` 强制重发。

1. `resolve-beta` 读取 `app/latest.json`、`app-beta/latest.json` 与 `app-beta` Release 的 `source-commit.txt` 标记。
2. 仅当 `main` HEAD 等于上次体验版发布的 `source-commit`、现有体验版版本严格高于稳定版且未 `force` 时跳过，不占用构建缓存；标记缺失（兼容旧体验版或手动发版）、有新提交，或稳定版追上/超过体验版时发布。
3. 版本由 `scripts/resolve-app-beta-version.ps1`（复用 `scripts/semver.ps1` 的 `Get-NextAppBetaVersion`）推导为固定前缀 `1.1.0-<yyyyMMdd>.<n>`：日期取 Asia/Shanghai 当日、现有 `app` 与 `app-beta` 清单统一日期中较晚者，序号在该日期已有最大序号（稳定版基版本视为 0）上递增，保证候选严格高于 `app` 与现有 `app-beta`；同日稳定版 `1.1.0-YYYYMMDD` 后发体验版为 `1.1.0-YYYYMMDD.1`，同日重跑为 `.2`、`.3` …，跨日归零为次日 `.1`；旧清单 `1.0.6` / `1.0.7-beta.20261222.1` 平滑过渡到 `1.1.0-YYYYMMDD.1`。`-SelfTest` 覆盖上述边界与 `source-commit` 跳过、强制发布，由 `scripts/check-windows.ps1` 的脚本离线测试运行。
4. `publish-beta` 以 `contents: write` 调用同一 `app-release.yml`，自动复用 `shared-key: app-release` 构建缓存、release profile、包结构断言、`latest.json`、`--latest=false` 与含 `releases/latest` 断言及 `source-commit.txt` 回读；版本文件在结束时恢复。自动发布不抢占 `Latest`，`genshin-db` / `game-data` 保持 Latest。

## `latest.json` 格式（schema 1，未签名）

```json
{
  "schema": 1,
  "id": "com.example.genshingo",
  "version": "1.1.0-20261223.1",
  "channel": "beta",
  "published_at": "2026-12-11T09:30:00Z",
  "notes": "本次更新……（简体中文纯文本）",
  "assets": {
    "windows-x86_64": {
      "url": "Genshin-Go-1.1.0-20261223.1-windows-x86_64.zip",
      "sha256": "<64 位小写十六进制>",
      "size": 14475291
    }
  }
}
```

| 字段 | 类型 | 规则 |
| --- | --- | --- |
| `schema` | 整数 | 首版固定为 `1`；客户端必须拒绝未知值 |
| `id` | 字符串 | 必须等于 `nsh.json` 的 `id`（`com.example.genshingo`） |
| `version` | 字符串 | 统一日期版本 semver 2.0.0（固定前缀 `1.1.0`：稳定 `1.1.0-YYYYMMDD[.N]`、体验 `1.1.0-YYYYMMDD.N`）；客户端只接受严格高于当前版本的版本，不做降级；通道由 `channel` 字段决定，不因版本号含 `-` 误判通道 |
| `channel` | 字符串 | `stable` 或 `beta`，必须等于客户端所请求的通道 |
| `published_at` | 字符串 | UTC ISO 8601，秒级，形如 `2026-12-11T09:30:00Z` |
| `notes` | 字符串 | 简体中文纯文本，直接来自发布说明文件 |
| `assets` | 对象 | 至少包含 `windows-x86_64`；未知平台键忽略 |
| `assets["windows-x86_64"].url` | 字符串 | 资产文件名，相对 `latest.json` 解析成同源 HTTPS 下载地址 |
| `assets["windows-x86_64"].sha256` | 字符串 | 64 位小写十六进制，下载时逐块校验 |
| `assets["windows-x86_64"].size` | 整数 | zip 的精确字节数 |

客户端解析约定（U2 按此实现）：

- 清单 URL 由通道硬编码，不接受用户输入的任意 URL。
- `url` 可以是文件名或相对路径，相对清单地址解析；解析结果必须是 HTTPS、与清单同源（GitHub Release 资产重定向除外），不能指向第三方主机。
- 大小上限建议 200 MiB；`sha256`/`size` 任一不符就丢弃下载并保留当前版本。
- 清单和资产都只走 HTTPS；回环 HTTP 仅用于离线测试夹具。

## 未签名风险（首版已知取舍）

首版既不对 exe 做 Authenticode 签名，也不对 `latest.json` 做签名。这意味着：

- **能防什么**：HTTPS 防传输篡改；SHA-256 + 大小校验防下载损坏、半包和传输中的替换。客户端因此不会安装“坏包”。
- **不能防什么**：无法向用户证明发布者身份，也无法阻止仓库写权限或 GitHub 账号被盗后替换 Release 资产（连同清单里的 SHA-256 一起换掉）。SHA-256 来自同一份清单，不能抵抗清单来源被攻破。
- 未签名的便携 exe 与 `Genshin-Go-Setup-<version>.exe` 首次运行都可能触发 SmartScreen 提示；这是预期行为，安装器同样不提权、不弹 UAC。

缓解措施：

- 仓库账号启用 2FA；只给发布者最小 `contents: write` 权限，不长期保存高权限令牌。
- 发布后回读（流水线已内置），发现资产被替换可及时下架。
- 发布说明与仓库公告只引导用户从本仓库 Releases 下载，不提供镜像。

后续签名（不在本 Issue 范围）的成本：Ed25519 清单签名需要离线生成并保管密钥、在 CI 配置 Secret、把公钥内置到客户端；轮换密钥还要一个同时信任新旧公钥的桥接版本，否则旧客户端无法升级到新公钥。评估通过后再单独开票。

## 包内 NSH 更新元数据

`nsh.json` 的 `updater.github` 只让 `nsh package` 生成 `nsh/assets/nsh-updater.json`（id/version/build 安装元数据），未配置 `publicKey`，也不生成任何密钥或签名。

本流水线**不使用** NSH 内置 `nsh/updater` 的默认更新源：它指向 `releases/latest`，而本仓库的 Latest 是资料包。U2 客户端只读取上面两个固定标签下的 `latest.json`，不要调用 NSH 内置 updater 的默认源。

## 应用目录约定

启动器是便携目录，更新时按条目替换 `Genshin-Go/` 下的内容，不属于新包的条目会被重命名并清理。

使用 Setup 安装时，同一个 `Genshin-Go/` 目录就是 `%LOCALAPPDATA%\Programs\Genshin-Go`，因此安装版的应用内更新走完全相同的 stage / finish / restart（见下节）；Inno Setup 的卸载器 `unins000.exe` / `unins000.dat` 按 `nsh-updater` 的“安装器保留文件”规则留在原地，卸载项不会因为一次应用内更新而失效。安装目录名必须是 `Genshin-Go`，且用户不能用 `/DIR` 把它改到其他名字，否则更新包的单根目录校验会拒绝安装。详见 [安装器说明](app-installer.md)。

**不要把个人文件（截图、存档、笔记、插件源码等）放进应用目录 `Genshin-Go/`。** 用户数据应留在 `%LOCALAPPDATA%\Genshin-Go`；需要长期保留的文件请放到应用目录之外。

## 退出后安装与手动回滚

下载完成（状态 `ready`）后，启动器不会在运行中替换自己：

1. 直接在下载目录校验更新包的 SHA-256 与大小，再检查应用目录可写（`can_install()`）；安装前审计会拒绝缺少主程序、字节码包 `nsh/bundle.nshc`、图标清单 `nsh/icon.ico`、游戏内代理或元数据缺失/重复/越界/链接/版本与目标版本不一致的归档，且审计失败不写回滚包。
2. 把当前应用目录打包为回滚包（见下），并把 `previous_version`、回滚包路径与 SHA-256 写入 `%LOCALAPPDATA%\Genshin-Go\updates\state.json`；回滚包同时包含主程序、`nsh/bundle.nshc`、元数据、图标与代理。
3. 启动隐藏 helper：`Genshin-Go.exe --internal-update-apply <父进程 PID> <更新包路径>`，界面随后关闭启动器。
4. helper 等父进程退出，`stage` 解压到应用目录旁的 `.nsh-updater-staged-<pid>.<seq>-Genshin-Go`，校验单一根目录与可执行文件后 `finish` 将主程序、字节码包、元数据、图标与代理作为同一批次替换；任一次改名失败都会按相反顺序恢复所有已改名条目，旧版本的主程序与字节码包保持原样。成功后启动新 `Genshin-Go.exe`。
5. Windows 不能在运行时删除旧 exe，所以替换时先改名为 `.nsh-updater-old-*`；下次启动清理这些文件，以及已退出进程遗留的 staged 目录。

失败只写 `%LOCALAPPDATA%\Genshin-Go\updates\helper.log`，不弹窗；旧版本继续可用。

### 回滚包与清理

- 路径：`%LOCALAPPDATA%\Genshin-Go\updates\rollback\Genshin-Go-<旧版本>.zip`。
- 内容：应用目录里的程序文件（exe、`nsh/`（含 `bundle.nshc`、`app.json`、`icon.ico`）、`GenshinGoAgent/` 等）。用户数据不在应用目录，因而不会进入回滚包，回滚也不会改动 SQLite 或 `settings.json`。TSX 回滚包同样包含主程序与字节码包并按同一批次替换；由升级前纯 Rust 版本生成的旧回滚包没有字节码包，仍可完整恢复为旧版。
- 只保留最近 1 份；启动时删除超过 90 天的回滚包；写新回滚包前若空间不足，先清理旧的，仍不足则拒绝安装并保留当前版本。
- 文件名只允许 `Genshin-Go-<semver>.zip`；手动回滚前重新校验文件名、版本与 SHA-256，走同一套 stage / finish / restart。

### 边界分支

- 应用目录不可写（例如放在 `Program Files`）：拒绝安装并提示“当前目录不可写，请从发布页手动下载新版本”。**不提权、不弹 UAC。**
- 文件被占用或已有另一个启动器在安装：`updates/.lock` 记录持有者 PID；活进程持锁时提示关闭其他 Genshin-Go 窗口后重试，死进程留下的锁在下次启动清理。
- 上次安装中断：启动时把 `installing` 状态改为失败并保留当前版本，等待用户重试或手动回滚。
- 替换会删除不属于新包的条目：任何个人文件都不要放进应用目录 `Genshin-Go/`。

### 本地验证

测试绝不真正安装：用临时目录，并设置 `GENSHIN_GO_APP_UPDATE_APPLY=noop`，此时只 `stage` 校验并丢弃，不执行 `finish`；`cargo test -p genshin-go-workbench --lib app_update` 还覆盖在临时目录内真实同批次替换主程序与字节码包、回滚恢复二者、改名半途失败完整恢复旧状态，以及损坏/缺字节码/版本或 id 错配/重复条目的归档拒绝。

回环夹具覆盖成功下载（含中文说明）、Range 续传、资产被改、清单超时、版本不高于当前（含体验版远端低于当前版本时只报旧版本且不下载）、清单损坏/字段缺失/通道不符、404/500，以及 zip 穿越路径在 stage 前拒绝；生产包不再携带全局 env 序列夹具，`scripts/check-windows.ps1` 启动的临时 `127.0.0.1` HTTP 夹具按「有效包 → 坏包 → 504 超时 → 已是最新」和体验版旧清单驱动端到端测试，失败文案由类型化错误映射生成。实机替换与回滚记录见 [validation/issue-158.md](validation/issue-158.md)，TSX 打包与自更新验证见 [validation/issue-245.md](validation/issue-245.md)。

## 本地自检

```powershell
./scripts/check-static.ps1
./scripts/resolve-app-beta-version.ps1 -SelfTest
./scripts/assert-app-package.ps1 -ZipPath <zip> -Version <version>
./scripts/write-app-manifest.ps1 -ZipPath <zip> -Version <version> -Channel beta -Notes (Get-Content docs/release-notes/app-beta.md -Raw) -OutputPath latest.json
./scripts/test-packaged-app.ps1 -AppDir <临时目录>/Genshin-Go
./scripts/measure-memory.ps1 -AppPath <临时目录>/Genshin-Go/Genshin-Go.exe -ArchivePath <zip> -Label packaged-tsx
```
