# #175 Program Files 安装非提权修复：管理员重启与状态修复验证记录

验证日期：2026-12-12，分支 `IannTao/175`（基线 `0f5f44f`）。目标：修复 `C:\Program Files` 安装、启动器未提权时点「修复」直接报 `os error 5`、失败后界面卡死、`game-verify.json` 留下虚假「继续修复」记录的问题。按 owner 决定，不做事中 UAC 提权，改为提示用户以管理员身份重启启动器，并在重启后接着完成同一批待修复文件。

## 实现摘要

- **修复前可写性预检**：`verify_windows::repair` 在创建 `.genshin-go-verify-*` 暂存目录之前，分别探测暂存父目录与游戏目录（创建并删除一个探测目录）。不可写且当前未提权时，不再尝试下载与应用，而是把 `game-verify.json` 记为 `phase = needs_elevation`（含目录、目标版本与待修复文件），返回 `RepairReport::NeedsElevation`。
- **卡片提示与按钮**：`VerifyPhase::NeedsElevation` 显示「需要管理员权限」，提示「当前游戏目录需要管理员权限才能修复…」，主按钮「以管理员身份重启启动器」、次按钮「取消」；此时隐藏「开始校验」「修复 N 个问题文件」等会误导的操作。
- **管理员重启**：点主按钮后，当前实例先确认待修复任务已落盘，再启动一个同名可执行文件的隐藏短生命周期助手（`--internal-elevated-relaunch <pid>`）。助手等待当前进程退出后再用 `ShellExecute` 的 `runas` 启动启动器，避开 `singleInstance` 把新实例转交给旧实例而丢失重启。没有常驻提权进程，也没有后台静默提权。
- **重启后恢复**：`needs_elevation` 记录的下一次运行走 `VerifyRecovery::Resume`；启动器从 `pending_repair()` 恢复「有未完成的修复」，点「继续修复」用保存的选择继续下载、等待游戏退出并应用，不需要重新校验。
- **取消**：`discard_pending_repair()` 只删除 `needs_elevation` 记录（证明尚未写入任何游戏文件），卡片回到「已取消」并重新提供「开始校验」；已经开始的修复不会被取消掉。
- **错误映射**：`windows::io_error` 把 Windows 5（拒绝访问）、32（占用）、112（空间不足）及 `PermissionDenied` 映射为中文原因与下一步，裸 `os error` 只写入调试日志，不再作为唯一信息暴露。
- **状态机修复**：新修复任务在版本、清单、选择与磁盘空间都确认后才写入 `phase = downloading`，未真正开始时失败不会留下可恢复记录；`Err` 结束的修复不再把 `verify_resumable` 钉为真，失败后仍提供「开始校验」；`target` 为空且阶段需要版本的残留记录（旧版 `downloading` 残留）与无法解析的记录在读取时直接清理，`pending_repair` 不再显示虚假的「继续修复」。
- 未改动校验算法、官方清单来源、修复应用的目录锁与回退语义；用户可写目录（便携版）行为不变。

## 自动化检查

| 检查 | 结果 |
|---|---|
| `cargo clippy --locked -p genshin-go-workbench --all-targets -- -D warnings` | 通过 |
| `cargo test --locked -p genshin-go-workbench --lib game_install` | 108 passed / 1 ignored |
| 隔离夹具 UI 测试 `--filter 'administrator restart'` | 1 passed |
| 隔离夹具 UI 测试 `--filter 'keeps verification available'` | 1 passed |
| `./scripts/check-windows.ps1` 全量 | 通过，约 47 分（该 worktree 首次全量，冷编译占多数） |

全量各阶段（2026-12-12 19:46~20:34，日志 `.scratch/full-check-175.log`）：

| 阶段 | 结果 |
|---|---|
| `check-static.ps1`（格式/零宽字符/架构分层/UI 规范/数据目录隔离/NSH 版本/应用版本/文档链接） | 全部通过 |
| Rust Clippy（`-D warnings`） | 通过 |
| `cargo test --locked --lib` | core 213 passed / 6 ignored；ui 3 passed；workbench 357 passed / 1 ignored |
| 脚本离线测试（Issue 同步、子任务发布） | 通过 |
| NSH 根项目 `nsh check` / `nsh test` | 通过，34 tests / 34 passed（11m 31s） |
| NSH 隔离夹具 `nsh check` / `nsh test` | 通过，79 tests / 79 passed（4m 13s） |

冷编译阶段较长（`nsh` 的 describe/test crate 分别约 10m45s、4m），超过 40 分钟；全部阶段无失败，随后真机复验在 20:34 后开始。

新增/更新的 Rust 测试：

- `verify_windows::tests::a_protected_installation_saves_the_task_for_an_elevated_restart`：注入「不可写、未提权」探测，断言返回 `NeedsElevation`、不创建暂存目录、`game-verify.json` 记录 `needs_elevation` 与 3 个待修复文件；随后注入「可写、已提权」并用空选择继续，断言同一任务完成且记录被清理。
- `verify_windows::tests::an_elevated_run_that_is_still_read_only_reports_the_directory`：已提权仍不可写时返回含目录与下一步的中文错误，不写记录。
- `verify_windows::tests::a_pending_task_can_be_discarded_only_before_any_file_was_written`：`needs_elevation` 记录可取消；`downloading` 记录拒绝取消。
- `verify_windows::tests::a_stale_downloading_record_without_a_target_self_heals`：写入 `phase = downloading`、`target` 为空的残留记录，`pending_repair()` 返回空并删除记录，随后新的修复仍能完成。
- `verify_windows::tests::a_corrupt_repair_record_is_dropped_instead_of_blocking_repairs`：损坏 JSON 记录被清理而不是永久阻断修复。
- `verify_windows::tests::write_access_probe_accepts_a_temporary_directory_and_rejects_a_file`：可写临时目录探测成功，位于普通文件下的探测失败。
- `game_install::tests::a_repair_that_stopped_before_writing_offers_a_new_scan`：`Err` 收尾的修复不再保持可继续状态，卡片重新提供「开始校验」。
- `game_install::tests::failed_repairs_stay_visible_and_rolled_back_ones_can_retry`：需手动回退的失败同时保留「重新修复」与「开始校验」。
- `game_install::tests::needing_elevation_shows_the_restart_prompt_instead_of_repair_actions`：管理员权限阶段显示专门文案、隐藏校验/修复按钮、侧栏显示原因。
- `verify::tests::phases_distinguish_running_resumable_and_terminal_states`、`verify::tests::applying_and_verifying_block_launch_but_downloading_does_not`：`needs_elevation` 不阻止启动、恢复语义为继续，且作为待处理任务显示。
- `windows::tests::system_write_errors_become_readable_reasons`：5/32/112 与 `PermissionDenied` 映射为中文并可读，不出现裸 `os error`。

隔离夹具 UI 测试（`tests/.fixture`，使用 fake 宿主，不弹真实 UAC）：

- `keeps verification available after a repair failed before writing`：模拟拒绝访问失败后仍显示「开始校验」且可再次校验。
- `prompts for an administrator restart when the game directory needs elevation`：只读目录模拟显示提示与两个按钮，「以管理员身份重启启动器」触发 fake 重启，取消后回到可校验状态。

## 真机复验

2026-12-12 21:00~21:26，使用本分支临时打包（`nsh package --target windows`，12m25s）并运行在
`C:\Users\tyc\AppData\Local\Temp\gg-acceptance\run-175\out\Genshin-Go`，游戏目录为真实
`C:\Program Files\Genshin Impact\Genshin Impact Game`，应用数据目录为
`C:\Users\tyc\AppData\Local\Temp\gg-acceptance\run-175\data`。owner 批准了 3 次 UAC（篡改助手、
启动器重启、提权 UIA 驱动），证据目录
`C:\Users\tyc\AppData\Local\Temp\gg-acceptance\evidence-175\`。

| 步骤 | 结果 | 证据 |
|---|---|---|
| 非提权启动，预置的旧 `downloading` / 空 `target` 记录自愈 | 启动后 `game-verify.json` 被删除，界面无「继续修复」 | `ui-tree-initial.json`、`ui-initial.png` |
| 篡改前校验（非提权） | `共检查 2974 个文件：缺失 0，大小不符 0，哈希不符 0` | `ui-tree-verify-before.json`、`verify-before.png` |
| 提权助手把 `20527480.blk` 改名为 `.accept-bak`（普通用户对 Program Files 只有 RX，无法改名） | `TAMPER: OK`；原文件消失、备份存在 | `elevated-operator.log`、`baseline.txt` |
| 篡改后校验 | `共检查 2974 个文件：缺失 1`，问题文件为 `YuanShen_Data/StreamingAssets/20527480.blk` | `ui-tree-verify-corrupt.json`、`verify-corrupt.png` |
| 非提权点「修复 1 个问题文件」 | 未出现 `os error 5`；卡片显示「需要管理员权限」「当前游戏目录需要管理员权限才能修复」，按钮为「以管理员身份重启启动器」「取消」；未创建 `.genshin-go-verify-*` 暂存目录 | `ui-tree-repair-elevation.json`、`repair-elevation.png` |
| 待修复记录 | `game-verify.json` 为 `phase=needs_elevation`、`target=7.2.0`，含 1 个待修复文件 | 见 `elevated-journal-trace.txt` 与 `repair-elevation` 记录 |
| 点「以管理员身份重启启动器」 | 旧实例（pid 23500）退出，隐藏助手（pid 11956，`--internal-elevated-relaunch 23500`）启动，随后 `runas` 启动新实例（pid 40860，token elevation=1） | `elevated-driver.log`、进程与令牌检查记录 |
| 提权实例恢复并继续修复（同一份 `needs_elevation` 记录） | 21:21:42 点「继续修复」；21:25:04 `修复完成：已修复 1 个文件，重新校验全部通过` | `ui-tree-elevated-repaired.txt`、`elevated-repaired.png` |
| 重新校验 | `共检查 2974 个文件：缺失 0，大小不符 0，哈希不符 0，全部完整，无需修复` | `ui-tree-elevated-verify-clean.txt`、`elevated-verify-clean.png` |
| 启动游戏 | 首页点「普通启动」→「已请求启动游戏」，`YuanShen.exe`（pid 23096）启动，10 秒后退出 | `ui-tree-elevated-game-launch.txt`、`elevated-game-launch.png` |
| 文件恢复 | 原文件 1210 B，MD5 `70e61b23822525faca3c3a5077ca6822`，SHA-256 `C73E06A0…89ADDB`；`.accept-bak` 已删除；`.genshin-go-verify-*` 暂存目录 0 个；修复记录已清理 | `file-restore.txt`、`elevated-operator.log` |

说明与偏差：

- `Program Files` 的游戏文件改名与读取需要管理员权限，因此篡改与恢复通过一个限时提权助手完成；提权启动器本身仍遵守「不做后台静默提权」。
- 提权 `runas` 由 Windows 提升服务启动，**不继承调用方的 `GENSHIN_GO_DATA_DIR`**。第一次重启（21:17）因此让提权实例读到了真实 `%LOCALAPPDATA%\Genshin-Go`（并顺带自愈了真实目录里 #10 留下的旧记录），而不是临时数据目录。为保持临时数据目录隔离，验证时把同一个待修复记录通过用户级 `GENSHIN_GO_DATA_DIR` 交给随后启动的提权实例；真实用户不设置该变量，普通/提权实例天然使用同一目录，不存在这个偏差。
- NSH 0.9 的宿主窗口在自动化启动方式下初始为隐藏（旧的主分支包同样如此），验证时用 Win32 `ShowWindow` 显式显示；这与 #175 的修复逻辑无关，未在本票修改。
- 提权实例的按钮交互通过提权 PowerShell 的 UI Automation 完成（中完整性进程无法跨 UIPI 操作提权窗口），脚本为 `elevated-driver.ps1`，每一步的文本与截图均已落盘。

## 未执行项与边界

- 真机复验使用临时应用数据目录；提权 `runas` 不继承该环境变量，见上节偏差说明。真机未单独重跑「临时目录下的按钮重启由提权实例直接接续」这一条链路；重启助手本身（旧实例退出、助手、`runas`、提权令牌）与提权实例继续同一记录均已验证。
- 不做事中提权、常驻提权进程或后台静默提权；提权只发生在用户明确点击「以管理员身份重启启动器」后。
- 未改动 `game_install` 的校验算法与清单来源；便携版等可写目录的行为由现有修复测试继续覆盖。
- NSH 0.9 自动化启动时宿主窗口默认隐藏，与 #175 无关，未在本票处理。
