# #63 首页插件注入启动、协同扫描器与静默回退实机验收

验证桌面端主启动入口在开启「启用注入」与已启用游戏插件时的按钮提示、从预置 GitHub Release 下载真实插件压缩包、修改 `config.ini` 参数、`打开文件夹`、Windows 管理员提权挂起注入、GGScanner 启动同步协同，以及取消提权或注入异常时的静默单实例回退。

## 复验准备

使用独立隔离数据目录运行桌面原生启动器，避免影响日常使用的配置与授权数据：

```powershell
$env:GENSHIN_GO_DATA_DIR = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-issue63-' + [guid]::NewGuid())
cargo run --locked
```

> 若通过 `nsh run` 启动，同样预先设置 `$env:GENSHIN_GO_DATA_DIR` 后执行 `nsh run`。

## 实机核对清单

1. **首页默认状态**：首次进入「首页」确认或自动识别有效国服官服目录（含 `YuanShen.exe`）后，确认单一主按钮显示「普通启动」。
2. **预置插件安装与参数调整**：
   - 进入「插件管理」，开启「启用注入」总开关（确认二次确认弹窗默认聚焦「取消」后点击「开启注入」）。
   - 点击「获取插件」，确认列出预置仓库最新 Release `.zip` 资产并下载安装至少两款轻量游戏插件（如 `FPS.zip`、`MainUICustomizer.zip`），再点击「打开文件夹」核对资源管理器打开隔离 `Plugins` 目录。
   - 展开任一插件的「插件设置」，修改参数（如帧率上限），核对插件子目录 `config.ini` 原位更新且文件编码、注释保留完整。
3. **管理员提权挂起注入（点击 UAC「是」）**：
   - 返回「首页」，核对唯一主按钮已更新为「启动游戏（已启用注入）」。
   - 点击「启动游戏（已启用注入）」，在系统 UAC 提权弹窗点击「是」。
   - 核对只拉起一个 `YuanShen.exe` 进程，游戏正常进入登录/游戏界面且已启用插件效果生效；如同时启用 GGScanner 启动同步，核对先完成扫描器准备再启动游戏并在游戏退出后仅关闭专用扫描器。
4. **取消提权静默回退（点击 UAC「否」）**：
   - 退出游戏，再次点击首页「启动游戏（已启用注入）」。
   - 在系统 UAC 提权弹窗点击「否」（取消提权）。
   - 核对启动器**不弹出任何阻断式错误恢复对话框**，自动静默回退为常规启动，桌面仅启动一个不带插件注入的 `YuanShen.exe` 实例，首页状态显示「已请求启动游戏」。
5. **独立性核对**：切换「角色资料」UID 或检查「系统设置 → 备份与恢复」，确认 `Plugins` 目录与注入开关独立于米游社授权和 UID 业务备份。

## 验证状态

- **自动化验证（已通过）**：`cargo fmt`、`./scripts/check-static.ps1`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、`cargo test --locked --lib`（`71 passed; 0 failed; 7 ignored`，含 `System32\version.dll` 挂起远程加载烟雾测试与 `LayoutHarness` 首页多分辨率和深浅主题几何检查）、`./scripts/check-windows.ps1 -OnlyNsh`（根项目 `106 tests: 99 passed, 0 failed, 7 skipped`，含备份与 UID 隔离交互测试；隔离夹具 `60 tests: 60 passed, 0 failed`，含按钮状态、目录字母序、静默回退、防重入与 GGScanner 协同）、`./docs/specs/test-launcher-ticket-sync.ps1`、`./scripts/test-publish-subissues.ps1` 及 `cargo build --locked`（`Cargo.lock` 无变动）。
- **Windows 实机 UAC 与 `YuanShen.exe` 实测（已通过，2026-11-28）**：已在 Windows 桌面环境使用独立隔离数据目录搭配国服官服 `YuanShen.exe` 完成实机验收，用户确认首页主按钮状态切换、插件安装与 `config.ini` 参数保存、UAC 提权挂起注入单实例运行、取消 UAC 无阻断弹窗静默回退及 UID/备份独立性均正常无问题。
