# #107 游戏签到独立开关、跨日唤醒与异常恢复路径

验证日期：2026-12-05。固定起点：`531c2b7`（`main`）。

## 自动化验证

- `./scripts/check-windows.ps1` 全部通过：静态检查、Clippy（`-D warnings`）、Rust 单元测试（256 passed，7 ignored）、根 NSH 检查与测试（292 passed，7 skipped）、隔离夹具 81 项测试。
- 新增或扩展的 Rust 单元测试：
  - `game_sign_in::tests::labels_closed_verification_and_authorization_states`
  - `game_sign_in::tests::restores_verification_for_today_and_authorization_across_days`
  - `game_sign_in::tests::persisted_statuses_round_trip_through_their_database_text`
  - `game_sign_in_service::tests::treats_risk_markers_and_captcha_prompts_as_verification`
  - `local_db::tests::persists_game_sign_in_preference_and_daily_records_per_account_and_uid`（补充关闭状态写盘与重开恢复断言）
- 新增隔离夹具端到端测试：
  - `keeps automatic game sign-in disabled across restarts without stopping community sign-in`
  - `checks game sign-in automatically after a new Beijing day and a system resume`
  - `completes a new Beijing day's game sign-in without reopening`
  - `keeps today's verification pause across a launcher restart`
  - `retries timed-out game sign-in twice before offering an in-place retry`
  - `pauses automatic game sign-in after verification without affecting community sign-in`
  - `pauses game sign-in when authorization expires and resumes after the shared rescan`

## 覆盖的验收行为

- 「原神游戏签到」分区新增「自动游戏签到」开关，默认开启并通过 `game_sign_in_settings` 持久化；关闭状态在重启后保持。
- 关闭自动签到后，启动器打开、北京跨日与系统唤醒均不发起游戏签到请求；社区签到仍独立执行；「立即游戏签到」可手动触发一次并刷新记录。
- 自动签到按 `community_clock()` 的北京日期与累计休眠时长每秒复检；跨日与休眠恢复后检查当天未完成记录。
- 游戏签到超时按 1 秒、2 秒退避重试 2 次；仍失败时显示「今日签到失败（网络超时）」与「重试游戏签到」，手动重试成功后恢复。
- `retcode 1034`、响应风险标记或验证码提示映射为安全验证，仅暂停当天游戏签到自动重试；社区签到继续自动执行，手动重试成功后恢复。
- `-100` 或 HTTP 401 映射为授权不可用，暂停自动签到并复用页内共享「重新扫码」续期入口；续期成功后自动恢复游戏签到。
- 授权不可用时社区签到与游戏签到共享的「重新扫码」入口在账号管理区去重，避免重复出现。
