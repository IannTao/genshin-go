# #158 回环更新夹具与实机替换/回滚验证

验证日期：2026-12-12。目标：补齐应用更新的离线回环夹具，并用临时安装目录、临时数据目录和本地 HTTP 服务走通检查、下载、退出后安装、只读目录、断点续传与手动回滚。

本记录按当前**未签名清单**口径验证：`latest.json` 只有 schema、id、version、channel、notes、assets，没有签名步骤，也不依赖 GitHub Actions 门禁。全部测试与实机验证都使用 `GENSHIN_GO_DATA_DIR` 临时目录，没有读写真实 `%LOCALAPPDATA%\Genshin-Go`。

## 回环夹具

`GENSHIN_GO_APP_UPDATE_URL` 指向 `127.0.0.1` 的本地 HTTP 服务；后续 [#194](https://github.com/IannTao/genshin-go/issues/194) 已移除生产包内的序列夹具环境变量，验证脚本改为启动临时回环 HTTP 服务按「有效包 → 坏包 → 504 超时 → 已是最新」返回真实响应，`GENSHIN_GO_APP_UPDATE_APPLY=noop` 与 `GENSHIN_GO_APP_UPDATE_AUTO_CHECK=off` 的注入方式不变。

| 场景 | 测试 |
| --- | --- |
| 成功路径：清单 + 资产 + 中文 notes | `loopback_check_downloads_and_persists_ready`（新增 notes 内存与 `state.json` 持久化断言） |
| 断点续传：第一次中途断开，第二次带 Range | `resume_uses_range_after_a_dropped_response` |
| 服务器忽略 Range 或返回 416 | `server_ignoring_range_restarts_from_zero`、`range_not_satisfiable_restarts_from_zero` |
| 资产字节被改：拒绝并删除 `.part` | `bad_asset_sha_deletes_the_partial_file`、`oversized_asset_deletes_the_partial_file` |
| 清单超时 | `manifest_timeout_reports_timeout_without_downloading`（`start_paused`，不等待真实 30 秒） |
| 版本不高于当前：不下载 | `loopback_up_to_date_does_not_download` |
| 清单损坏 / 字段缺失 / 通道不符 / schema 不支持：不请求资产 | `rejected_manifests_never_request_the_asset` |
| 404 / 500：失败、退避、不 panic | `loopback_errors_fail_silently_and_schedule_backoff` |
| zip 含 `../evil`：stage 前拒绝 | `traversal_archives_are_rejected_before_staging_or_backup` |
| 安装审计：绝对路径、双根目录、符号链接、上限 | `audit_rejects_traversal_absolute_and_link_entries`、`audit_rejects_symlinks_and_oversized_entries` |
| 启动清理：旧 `.part`、状态临时文件、保留最新回滚包 | `startup_cleanup_expires_parts_and_forgets_missing_archives`、`startup_cleanup_keeps_the_newest_rollback_archive` |
| 已消费归档的状态清理 | `consumed_archive_state_is_cleared_for_updates_and_rollbacks` |
| 只读目录文案 | `update_failure_copy_names_the_read_only_directory` |

UI 夹具现由 `scripts/check-windows.ps1` 启动的临时本地回环 HTTP 服务驱动，并继续注入 `GENSHIN_GO_APP_UPDATE_APPLY=noop` 与 `GENSHIN_GO_APP_UPDATE_AUTO_CHECK=off`。

## 实机验证

环境：

- 当前安装：`C:\Users\tyc\AppData\Local\Temp\gg-acceptance\run-158\install-a\Genshin-Go`，起始版本 1.0.0。
- 本地服务：`http://127.0.0.1:18080/latest.json`，清单版本 1.0.1，资产为 `Genshin-Go-1.0.1-windows-x86_64.zip`；版本元数据改为 1.0.1，并加入 `issue-158-1.0.1.txt` 标记文件，用来证明替换来自构造包。
- 数据目录：`run-158\data-*`，全部为临时目录。
- 应用窗口在当前测试环境里启动后保持隐藏（`NshWindow` 未显示）；验证时用 `ShowWindow` 显示同一窗口后再通过无障碍树操作，不修改应用代码。
- 证据目录：`C:\Users\tyc\AppData\Local\Temp\gg-acceptance\evidence-158\`。

### 1. 检查 → 自动下载 → 退出后安装 → 1.0.1 启动

- `data-o` 自动检查在启动延迟后请求清单并下载 27,467,418 字节资产，`state.json` 进入 `ready`。
- 更新页显示“当前版本 1.0.0”“版本 1.0.1 已下载，重启后更新”。
- 点击“立即重启并更新”后应用退出，helper 等待父进程退出、写回滚包并替换文件；新进程启动，`nsh/app.json` 变为 1.0.1，包内标记文件出现，`state.json` 为 `done`，消息“已安装版本 1.0.1”。
- 证据：`02-updated-1.0.1.png`、`02-install-done-state.json`、`02-installed-version.txt`、`02-installed-marker.txt`、`02-installed-dir.txt`。

### 2. 运行中替换：旧 exe 改名与下次启动清理

- 安装时每 5 ms 轮询应用目录，记录到 `.nsh-updater-old-39976-Genshin-Go.exe`（39,484,928 字节）以及旧的 `dxcompiler.*`，说明运行中的 exe/dll 先改名后替换。
- 新进程启动后，`AppUpdateService` 的启动清理删除这些 `.nsh-updater-old-*`；证据文件在安装后不再出现。
- 另建一个 `.nsh-updater-old-999-Genshin-Go.exe`，重启应用后确认被删除，覆盖“下次启动清理”路径。
- 证据：`06-old-exe-rename.txt`、`06-old-exe-before-launch.txt`、`06-old-exe-after-launch.txt`。

### 3. 只读目录：给手动下载，不弹 UAC

- 对安装目录及其父目录拒绝 `AD,WD` 后，`staging` 探针无法创建，`can_install()` 为 false。
- 用包含本次文案修复的 release 构建复跑：更新页显示“更新未完成”，提示“当前目录不可写，请从发布页手动下载新版本。”，按钮变为“打开发布页”；没有启动 helper，也没有 UAC 提示。`state.json` 停留在 `failed`，`previous_version`、回滚包均为空，进程列表里只有一个主进程。
- 证据：`03-readonly-message-fixed.png`、`03-readonly-fixed-state.json`、`03-readonly-processes.txt`、`03-readonly-parent-entries.txt`（修复前对照：`03-readonly-message.png`、`03-readonly-state.json`）。

### 4. 坏包 / 断网 / 中途杀进程：`.part` 续传，旧版本可用

- 中途杀进程：下载限速后，在 `.part` 达到 1,816,192 字节时强制结束应用；`.part` 保留，`state.json` 为 `downloading`。旧 1.0.0 仍可正常启动。
- 续传：重新启动后手动检查，服务日志记录 `Range: bytes=1816192-`，返回 206，最终 `ready`，`.part` 被重命名为完整 zip。
- 资产被改：清单写入错误 SHA-256，自动检查失败并删除 `.part`/`.zip`，旧 1.0.0 继续运行。
- 证据：`09-resume-and-fixture-requests.log`、`09-resume-range-lines.txt`、`04-bad-package-state.json`、`04-bad-package-old-version-running.txt`、`04-server-requests.log`。

### 5. 手动回滚：回到备份版本，数据目录不变

- 在修复启动清理后，使用官方 1.0.0 包作为记录的 `Genshin-Go-1.0.0.zip` 回滚包，写入 `previous_version`、`rollback_path` 与 `rollback_sha256`；已安装的 1.0.1（含本次修复的 release 构建）启动后回滚卡仍在。
- 点击“回滚到 1.0.0”并确认后，helper 校验文件名、版本与 SHA-256，替换应用目录并重启；`nsh/app.json` 回到 1.0.0，构造包标记文件消失，`state.json` 消息“已安装版本 1.0.0”。
- 数据目录对比：24 张 SQLite 表中 23 张行数完全一致；`playtime_sessions` 在应用运行期间由 4 变为 5（应用自身记录的游玩会话，不是回滚写入）。`settings.json` 前后都不存在。回滚包只包含应用文件，不含数据库或设置。
- 证据：`07-rollback-confirm.png`、`07-data-before-rollback-counts.txt`、`08-data-after-rollback-counts.txt`、`07-*-before-rollback.*`、`08-*-after-rollback.*`、`07-rollback-archive-entries.txt`（0 个数据库/设置条目）、`08-rollback-done-state.json`、`08-rolled-back-version.txt`。

### 6. 两个实例：单实例生效

- 第一个实例运行时启动第二个进程，第二个 PID 在 3 秒内退出，系统中只保留第一个 `Genshin-Go.exe`。
- 更新安装锁另有单元测试 `install_lock_refuses_a_live_owner_and_takes_over_a_dead_one`，活进程持锁时拒绝，死进程锁在启动清理时移除。
- 证据：`05-single-instance-before.txt`、`05-single-instance-after.txt`。

## 验证中发现并修复的问题

1. **启动清理会删除全部回滚包**：`cleanup_rollbacks` 以 `keep=None` 调用 `prune_rollbacks`，旧逻辑会删除所有回滚包，导致更新后重启就再也无法手动回滚。改为“无显式 keep 时保留最新一份”，新增 `startup_cleanup_keeps_the_newest_rollback_archive`。
2. **只读目录文案被泛化**：`friendly_update_failure` 把“目录不可写”和“不支持应用内更新”合并成同一句，更新页看不到“不可写”。拆成两条文案，新增 `update_failure_copy_names_the_read_only_directory`。
3. **杀进程留下状态临时文件**：`atomic_write` 的 `.state.json.*.tmp` 在进程被杀后残留。启动清理现在删除这些临时文件，并在原清理测试中断言。
4. **回滚成功后回滚卡仍显示**：helper 安装回滚包后没有清空 `previous_version`/`rollback_path`，会继续提供“回滚到 1.0.0”。新增 `mark_archive_consumed`，回滚成功后清空回滚记录但保留归档文件，并新增单元测试。

## 门禁

- `cargo test --locked --lib app_update`：43 passed。
- `cargo clippy --locked --workspace --all-targets -- -D warnings`：通过。
- `./scripts/check-static.ps1`：通过。
- `./scripts/check-windows.ps1`（并入 main `a91de08` 后本地全量）：通过。Rust 单测 363 passed / 1 ignored；NSH 根项目 34 passed；NSH 隔离夹具 79 passed。冷编译在 NSH 夹具构建阶段耗时较长，全量约 48 分钟，完成后无失败。

合并提交：`1f3434e`（#158 变更 `c5907a1` 并入 main `a91de08`）。
