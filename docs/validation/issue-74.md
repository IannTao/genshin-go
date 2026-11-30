# #74 全量 NSH 交互回归与机械检查验收

本记录覆盖 Issue #74 的自动化验收范围：内置抓包在普通启动中的可自动化交互场景、双轨来源切换回归，以及全仓机械检查。真实 `pktmon`、Windows UAC 与游戏登录仍按父规格 #64 留给 #75 的 Windows 国服官服实机记录。

## 场景覆盖

| 场景 | 交互测试 | 观察结果 |
| --- | --- | --- |
| 拒绝提权 | `capture.test.ts › reports denied elevation and still launches the game without capture` | 显示「内置抓包监听未启动：已取消内置抓包管理员权限请求」与「已改为仅启动游戏」；游戏照常启动，本次不创建抓包会话 |
| 监听未就绪 | `capture.test.ts › reports a listener that never becomes ready and still launches the game` | 使用生产文案「内置抓包辅助进程在监听就绪前退出」并进入「阶段 监听未启动」诊断；游戏照常启动 |
| 准备超时 | `capture.test.ts › times out a listener that never becomes ready and still launches the game` | 15 秒后显示「等待监听就绪超过 15 秒」，游戏照常启动 |
| 直接启动 | `capture.test.ts › starts the game while capture prepares, reports a launch failure, and runs one sync per launch` | 准备阶段「直接启动游戏」跳过本次同步，重复点击不重复启动 |
| 取消同步 | `capture.test.ts › explains a quiet listener before any game traffic arrives`、`saves each arrived category before a cancel and keeps it after reopening` | 取消后结束本次同步并关闭抓包会话，已到达类别保留 |
| 超时诊断 | `cargo test --locked --lib capture::sync::tests` | 300 秒同步总超时的阶段、计数、部分结果与最近传输错误由 Rust 单测覆盖；交互套件不等待 5 分钟 |
| 夹具重放旧会话 | `capture.test.ts › keeps an ended session's categories until a new login replaces them` | 旧会话的登录与物品批次落库后数据源结束，显示「内置抓包未再收到数据」与部分结果；再次普通启动回放完整登录后四类记录替换旧部分结果，重开应用可查完整角色、武器、圣遗物与成就 |
| 失败保留已有数据 | `capture.test.ts › keeps previously saved categories when a later capture start fails` | 完整登录落库后，下一次拒绝提权只报告监听未启动，既有四类记录不受影响 |
| 部分类别到达 | `capture.test.ts › saves each arrived category before a cancel and keeps it after reopening`、`keeps the categories saved so far when the game exits during sync` | 武器、圣遗物先落库，角色与成就未到时保留部分结果与成就界面引导 |
| 来源切换 | `scanner.test.ts › keeps built-in capture as the default source and persists route changes`、`saves and disables scanner sync in Game Management and routes login B without changing browsed UID A or tab` | 默认内置抓包；切换外部来源后按外部路线准备，停用或切回后普通启动重新走内置抓包并持久化 |

## 测试接缝

- 根组件测试仍由 `check-windows.ps1` 注入临时 `GENSHIN_GO_DATA_DIR`、离线 `GENSHIN_GO_PLUGIN_CATALOG`、仓库 `GENSHIN_GO_GAME_DATA` 与绝对路径 `GENSHIN_GO_CAPTURE_FIXTURE`。
- 隔离夹具使用自身的临时数据目录和 `DesktopHost::start_capture` 记录源；`capture.rs` 继续回放 `src/capture/testdata/recorded_inventory.json`，旧会话场景在同一录制帧序列的第 5 帧后结束，不新增环境变量或夹具文件。
- `README.md` 测试小节登记了上述交互覆盖；`scripts/check-windows.ps1` 的注入与还原保持不变。

## 验证命令

```powershell
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --lib
./scripts/check-windows.ps1
```

## 验证结果（2026-12-01）

- `./scripts/check-windows.ps1`：静态检查、Clippy、离线票务脚本、NSH 根项目与隔离夹具全部通过。
- Rust `cargo test --locked --lib`：172 passed，0 failed，7 ignored。
- NSH 根项目：207 项，200 passed，0 failed，7 skipped。
- NSH 隔离夹具：72 项，72 passed，0 failed。
- 真实 `pktmon`、Windows UAC 提权与游戏登录未在本票自动化范围内重复执行。
