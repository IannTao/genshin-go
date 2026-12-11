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
./scripts/set-version.ps1 -Version 1.0.1 -Build 2
```

脚本会同时改写 `nsh.json`、两个 `Cargo.toml` 与 `Cargo.lock`，并回读确认。需要提交到仓库的版本变更（例如准备下一条稳定版产品线）在本地运行后再提交；`app-release.yml` 只在构建工作区临时改写，构建结束后恢复仓库文件，仓库基线不会因一次发布自动变化。

## 通道与固定标签

| 通道 | Release 标签 | 清单地址 |
| --- | --- | --- |
| 稳定版 `stable` | `app` | `https://github.com/IannTao/genshin-go/releases/download/app/latest.json` |
| 体验版 `beta` | `app-beta` | `https://github.com/IannTao/genshin-go/releases/download/app-beta/latest.json` |

- 每次发布覆盖同标签下的 `latest.json` 与新的版本 zip（`gh release upload --clobber`）；旧版本 zip 保留在标签里。
- Release 一律用 `gh release create <tag> --latest=false` 创建，保持 `genshin-db` / `game-data` 的 Latest 语义；应用更新不读 `releases/latest`。
- 不使用 workflow artifact：它需要登录、14 天过期、没有稳定 URL。

## 发布步骤

在 GitHub Actions 手动触发 `App release`（`.github/workflows/app-release.yml`）：

| 输入 | 说明 |
| --- | --- |
| `version` | 要发布的 semver，例如 `1.0.0`、`1.0.1-beta.20261211.1`；稳定通道不接受预发布版本 |
| `channel` | `stable` 或 `beta` |
| `notes_path` | 仓库内发布说明文件，默认 `docs/release-notes/app-beta.md`；稳定版用 `docs/release-notes/app.md` |

流水线依次做：

1. 校验 semver；稳定通道拒绝预发布版本；发布说明文件必须存在且非空。
2. 下载同通道现有 `latest.json`（404 视为首次发布）并比较版本：新版本必须严格更高。体验版还必须高于稳定通道当前版本，避免体验通道落后于稳定版。
3. `scripts/set-version.ps1 -Version <version> -Build <run_number>` 临时同步四处版本。
4. `nsh package --target windows` → `scripts/build-agent.ps1 -Release` → `Compress-Archive` 生成 `Genshin-Go-<version>-windows-x86_64.zip`。
5. `scripts/assert-app-package.ps1` 断言：zip 只有单一根目录 `Genshin-Go/`，没有 `..`、绝对路径、符号链接或重解析点，条目数与解压体积有上限，且包内存在
   `Genshin-Go/Genshin-Go.exe`、`Genshin-Go/nsh/app.json`、`Genshin-Go/nsh/assets/nsh-updater.json`、`GenshinGoAgent/GenshinGoAgent.dll`；`app.json` 与 `nsh-updater.json` 的 id/version 必须与本次发布一致。
6. `scripts/write-app-manifest.ps1` 计算 zip 的 SHA-256 与字节数，写出 `latest.json`。
7. 创建或更新固定标签 Release（`--latest=false`），上传 `latest.json` 与 zip（`--clobber`）。
8. **回读**：重新下载 `latest.json`，逐项比对 version/id/channel/published_at/url/sha256/size；再下载 zip 计算 SHA-256 与大小；并确认该 Release 的 `isLatest` 为 `false`。任一不一致即整批失败。
9. 无论成功失败，最后一步用 `git checkout --` 恢复被临时改写的版本文件。

发布完成后人工复核：

```powershell
gh release view app -R IannTao/genshin-go
gh release view app-beta -R IannTao/genshin-go
gh release list -R IannTao/genshin-go
```

`genshin-db` 应仍是 Latest。

## `latest.json` 格式（schema 1，未签名）

```json
{
  "schema": 1,
  "id": "com.example.genshingo",
  "version": "1.0.1-beta.20261211.1",
  "channel": "beta",
  "published_at": "2026-12-11T09:30:00Z",
  "notes": "本次更新……（简体中文纯文本）",
  "assets": {
    "windows-x86_64": {
      "url": "Genshin-Go-1.0.1-beta.20261211.1-windows-x86_64.zip",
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
| `version` | 字符串 | semver 2.0.0；客户端只接受严格高于当前版本的版本，不做降级 |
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
- 未签名的便携 exe 首次运行可能触发 SmartScreen 提示；这是预期行为。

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

**不要把个人文件（截图、存档、笔记、插件源码等）放进应用目录 `Genshin-Go/`。** 用户数据应留在 `%LOCALAPPDATA%\Genshin-Go`；需要长期保留的文件请放到应用目录之外。

## 本地自检

```powershell
./scripts/check-static.ps1
./scripts/assert-app-package.ps1 -ZipPath <zip> -Version <version>
./scripts/write-app-manifest.ps1 -ZipPath <zip> -Version <version> -Channel beta -Notes (Get-Content docs/release-notes/app-beta.md -Raw) -OutputPath latest.json
```
