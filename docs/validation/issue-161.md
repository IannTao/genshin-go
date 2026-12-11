# #161 托盘、关闭窗口行为与开机自启验证记录

验证日期：2026-12-12。目标：验证 `startup.on_close` 的退出/托盘两种行为、托盘菜单的显示与退出、单实例唤回，以及开机自启与 Windows 登录项的双向一致。

## 实现摘要

- `LauncherSettings` 新增加性字段 `startup.on_close`（`"quit"`/`"tray"`，缺字段默认 `"quit"`）。
- 关闭窗口始终走 `closeOnPress`：`quit` 调用 `quit()`；`tray` 隐藏主窗口，应用在 `QuitMode::Explicit` 下继续运行。
- 托盘仅在 `tray` 模式存在，菜单固定包含「显示主窗口」「退出」，左键点击托盘恢复窗口；托盘不单独指定图标，沿用应用现有图标资源，也未引入系统通知。
- 单实例由 `nsh.json` 的 `singleInstance: true` 与桌面入口的 `AppOptions.single_instance` 启用；第二次启动转发到已运行实例，`on_reopen` 显示并聚焦主窗口。
- 开机自启通过 `DesktopHost::login_item` / `set_login_item` 读取和修改系统登录项；原生实现调用 `nsh_core::element::desktop::{launch_at_login, set_launch_at_login}`，不写入 `settings.json`。
- 开发宿主、无登录项后端或设置失败时给出中文原因；设置成功后再次读取系统状态，系统仍标记关闭时不报告成功。

## 自动化检查

| 检查 | 结果 |
|---|---|
| `cargo test --locked -p genshin-go-core --lib settings::` | 9 passed |
| `cargo test --locked --lib`（全工作区，含新增托盘/自启测试） | core 207 passed / 6 ignored；ui 3 passed；workbench 310 passed / 1 ignored |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | 通过 |
| `./scripts/check-static.ps1` | 通过 |
| `./scripts/check-windows.ps1` | 通过（`nsh check`、根 `nsh test` 33/33、隔离夹具 76/76；见下方记录） |
| `nsh check` | 通过 |
| `nsh package --target windows` | 通过，产物 `nsh/app.json` 含 `"singleInstance": true` |

全量检查第一次运行时，`App.test.tsx` 的
`browses all encyclopedia categories and searches Chinese keywords without a UID`
在机器高负载下等待输入 11.7 秒后失败一次；单独运行该用例和再次全量运行均为 33/33 通过，
其余检查项两次均通过。

新增无头测试：

- `startup_card_reads_system_login_item_and_applies_changes`：注入 fake host，验证初始状态读取、开关写入 `true`/`false`、状态回读，以及外部改动后「刷新状态」重新读取。
- `startup_card_explains_an_unavailable_login_item_without_calling_it`：fake host 返回 `Unavailable` 时显示明确中文，按开关不会调用系统写入。
- `tray_close_behavior_round_trips_and_defaults_to_quit`：缺字段默认 `quit`，`tray` 持久化后可重新读取。
- `settings_appearance_and_update_preferences_survive_reopen`：同时断言 `startup.on_close` 写入 `settings.json` 为 `"tray"`。

## 打包与单实例配置

- `nsh.json` 仅新增 `"singleInstance": true`；版本、build、icon 等字段未改。
- `nsh package --target windows` 产物 `nsh/app.json` 包含 `"singleInstance": true`。
- 实际机器验证使用同一打包产物的临时副本，并把副本 `nsh/app.json` 的 `id` 改为 `com.example.genshingo.issue161`，避免与本机已手动运行的旧 nightly（同一 app id）互相覆盖单实例互斥量和登录项。代码路径、`singleInstance` 与登录项逻辑与本交付一致。

## Windows 实机验证

验证日期：2026-12-12，Windows 11（本机）。使用本次 `nsh package --target windows` 的产物
`%TEMP%\gg161-validate\Genshin-Go`；为避开本机已在运行的旧 nightly（同一 `com.example.genshingo`）
使用的单实例互斥量与登录项，副本 `nsh/app.json` 的 `id` 改为
`com.example.genshingo.issue161`（其它字段不动，`singleInstance` 仍为 `true`）。
所有运行都把 `GENSHIN_GO_DATA_DIR` 指向临时目录，验证记录和 Windows 登录项验证完成后清理。

| 项目 | 实际操作与观察 | 结果 |
|---|---|---|
| 关闭到托盘 | 「启动与窗口」选择「最小化到托盘」，`settings.json` 写入 `"on_close": "tray"`；等待首页渲染后向主窗口发送标题栏关闭消息（`WM_CLOSE`，与点击关闭按钮走同一条系统路径）。1 秒后主窗口 `IsWindowVisible=false`，进程仍存活；`Shell_NotifyIconGetRect` 返回托盘图标矩形 `4654,2100–4694,2160`。 | 通过 |
| 托盘恢复 | Windows 11 将本应用的托盘图标放入溢出区，系统未把它提升为常显。发送 Explorer 点击托盘图标时使用的 `WM_NSH_TRAY` / `NIN_SELECT` 通知后，主窗口重新显示并聚焦；打开托盘菜单选择「显示主窗口」也能恢复。 | 通过 |
| 托盘菜单与真正退出 | 打开托盘菜单并用 `PrintWindow` 截图，菜单项为「显示主窗口」「退出」；选择「退出」后进程结束，而非隐藏。 | 通过 |
| 二次双击唤回 | 托盘隐藏后再次启动同一个 exe：第二个进程在约 1 秒内以退出码 0 结束，第一个进程的主窗口重新显示。 | 通过 |
| 退出应用 | 设置切回「退出应用」后关闭主窗口，进程退出；`settings.json` 为 `"on_close": "quit"`，与改动前行为一致。 | 通过 |
| 开机自启双向一致 | UI 首次显示「未开启」；打开开关后 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `com.example.genshingo.issue161` 为带引号的 exe 路径，UI 显示「已开启」；退出并重新启动 exe 后 UI 仍显示「已开启」；外部删除 Run 值后点「刷新状态」显示「未开启」；外部写回 Run 值后刷新显示「已开启」，再关闭开关后 Run 值被删除。`settings.json` 始终没有登录项字段。 | 通过 |
| 登录启动 | 未注销或重启整机（见下方边界）。用 Run 值中注册的同一 exe 重新启动模拟登录启动，进程正常打开并读到「已开启」。 | 通过（模拟） |
| `nsh run` 不可用分支 | 以隔离数据目录运行 `nsh run`，打开「系统设置 → 常规」，登录项区显示「不可用：当前运行方式没有系统登录项，只有打包后的独立应用可以设置。」；按开关不会抛错或写入 Run 项，关闭窗口按默认「退出」结束开发宿主。 | 通过 |
| 启动后行为 | 常规页显示「启动后行为：显示首页」，没有「直接启动游戏」入口。 | 通过 |

验证中发现并修复：`window_visibility` 在主窗口枚举回调找到目标后提前返回 `FALSE`，
原实现把 `EnumWindows` 的 `FALSE` 当成错误，导致隐藏/唤回失败；现在以“是否找到窗口”判定，
实机隐藏和恢复均通过。

## 未执行项与边界

- 未执行真正的注销/重启整机；以运行 Windows `Run` 键中注册的命令模拟登录启动，并记录该限制。
- 未引入系统通知（S7 后续）。
