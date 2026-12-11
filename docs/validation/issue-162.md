# #162 文件日志、诊断导出与高级选项验证记录

验证日期：2026-12-12。目标：为 Windows 桌面版补齐本机文件日志、脱敏诊断包，以及「常规」页的日志入口与默认折叠的高级选项。

## 实现摘要

- 日志目录为 `<应用数据目录>/logs`，生产环境即 `%LOCALAPPDATA%\Genshin-Go\logs`。
- `apps/desktop/src/main.rs` 在挂载 UI 前调用 `genshin_go_workbench::logging::init()`，替换原来的 `env_logger::init()`；`RUST_LOG` 仍可覆盖启动级别，开发构建同时写 stderr。
- 文件按本地日期轮转，单文件达到 4 MiB 再按 `.1`、`.2` 分段；只保留最新 7 份日志，启动与新建分段时清理最旧文件。
- 写入前统一脱敏：`Cookie` / `Set-Cookie` / `Authorization` / `Proxy-Authorization`、`stoken` / `cookie_token` / `ltoken` / `ltuid` / `account_id`、`Bearer` 令牌、完整 9 或 10 位 UID、代理地址与 IPv4/IPv6 `host:port` 分别替换为 `[REDACTED]`、`[UID]`、`[ADDRESS]`。
- 诊断导出由 `crates/workbench/src/diagnostics.rs` 生成 ZIP，内容为 `environment.json`、`README.txt` 与 `logs/` 下最近日志；导出前再次套用同一套脱敏规则。保存位置由系统保存对话框选择，没有网络请求，也不会上传。
- `environment.json` 记录应用版本、系统版本、数据目录体积与文件数、资料包版本、更新状态（`updates/state.json` 的 phase / version / last_check_at / downloaded_version / message）。
- 「常规 → 数据与缓存」新增日志目录展示、`打开日志文件夹`、`导出诊断包`，并明确“只保存在本机”。
- 「高级选项」默认折叠，包含日志级别（错误/警告/信息/调试）、打开日志文件夹与重置更新状态。级别通过 `log::set_max_level` 立即生效，无需重启；`RUST_LOG` 在开发启动时优先。
- 重置更新状态使用确认弹窗，只删除 `updates/state.json`，保留已下载 ZIP，并提示重启启动器后生效。
- `LauncherSettings` 新增加性字段 `logging.level`（`error` / `warn` / `info` / `debug`，缺省 `info`）。

## 自动化检查

| 检查 | 结果 |
|---|---|
| `cargo test --offline --locked --lib` | core 208 passed / 6 ignored；ui 3 passed；workbench 336 passed / 1 ignored |
| `cargo clippy --offline --locked --workspace --all-targets -- -D warnings` | 通过 |
| `./scripts/check-static.ps1` | 通过 |
| `./scripts/check-windows.ps1` | 通过（含 `nsh check`、根 `nsh test` 33/33 与隔离夹具测试） |

新增测试：

- `logging::tests::sensitive_fields_are_redacted_from_log_lines`：构造含 Cookie、stoken、Authorization、Bearer、JSON 字段、完整 UID、代理地址与 `host:port` 的日志行，断言所有敏感串消失且替换标记存在。
- `logging::tests::log_files_rotate_by_size_and_keep_the_newest_entries`：用 256 字节上限写 40 条记录，断言生成多个文件、保留不超过 3 份且最新文件包含最后一条记录。
- `logging::tests::a_restart_appends_to_the_latest_segment`：同一天重启后继续写入已有最新分段，而不是回填较早的 base 文件。
- `logging::tests::log_names_order_by_date_then_segment`：覆盖按日期与分段排序，确保轮转清理顺序稳定。
- `logging::tests::levels_map_to_the_global_log_filter`：覆盖四级映射与 `RUST_LOG` 解析。
- `diagnostics::tests::export_contains_environment_and_redacted_logs`：向临时日志写入原始敏感行，导出 ZIP 后断言包内包含环境信息与日志，且 Cookie/stoken/授权头/UID/代理地址均不出现。
- `diagnostics::tests::export_without_logs_still_records_the_environment`：无日志时仍生成环境信息与占位说明。
- `diagnostics::tests::export_keeps_only_the_newest_log_files`：日志目录超过 7 份时只导出最新 7 份。
- `diagnostics::tests::export_failure_cleans_up_and_reports_the_error`：保存路径不可创建时返回可读错误且不留下半成品。
- `diagnostics::tests::resetting_update_state_keeps_downloaded_archives`：删除 `state.json` 后 ZIP 保留，重复重置与目录占位错误均安全。
- `settings::tests::log_level_round_trips_and_defaults_to_info`：缺字段默认 `info`，写入 `debug` 后可重新读取。
- `launcher::tests::general_log_controls_stay_local_and_advanced_options_are_collapsed`：无头宿主下日志目录可读、导出入口存在、打开日志文件夹不崩溃且给出原因；高级选项初始折叠，展开后切换 `debug` 立即改变全局级别并写入 `settings.json`；确认重置后 `state.json` 消失、已下载 ZIP 保留。

## 隐私口径

- 日志与诊断包不包含上传、遥测或崩溃上报代码；`panic = "abort"` 下也没有引入上传 hook。
- 导出只写用户选择的本机路径，UI、诊断包 README 与项目 README 均写明“只保存在本机”。
- 测试全部使用临时数据目录，未读写真实 `%LOCALAPPDATA%\Genshin-Go`。

## 未执行项与边界

- 未在真实 Windows 桌面上手工点击系统保存对话框；保存路径选择由 `nsh_core::element::pick_save_path` 提供，导出落盘与脱敏由单元测试覆盖。
- 更新页签仍由 #157 负责，本次未修改「更新」页签与 `crates/workbench/src/app_update*`。
- 不做“清除全部本地数据”、数据库 VACUUM、崩溃上传或开发者更新地址覆盖。
