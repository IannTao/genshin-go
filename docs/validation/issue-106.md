# #106 米游社原神游戏签到协议接入、本地持久化与米游社页基础展示

验证日期：2026-12-05。固定起点：`0301d43`（`main`）。

## 自动化验证

- `./scripts/check-windows.ps1` 全部通过：静态检查、Clippy（`-D warnings`）、Rust 单元测试、脚本离线测试、根 NSH 检查与 289 项测试、隔离夹具 74 项测试。
- 新增 Rust 单元测试：
  - `game_sign_in::tests::lists_seven_beijing_rows_and_marks_unchecked_dates`
  - `game_sign_in::tests::keeps_failed_and_successful_results_distinct`
  - `game_sign_in_service::tests::parses_reward_table_without_icons`
  - `game_sign_in_service::tests::parses_signed_and_unsigned_state`
  - `game_sign_in_service::tests::picks_the_signed_or_next_reward_by_month_total`
  - `game_sign_in_service::tests::classifies_success_already_signed_verification_and_authorization`
  - `game_sign_in_service::tests::maps_shared_failures_and_beijing_day`
  - `game_sign_in_service::tests::serializes_the_sign_body_for_the_verified_uid`
  - `miyoushe::tests::signs_ds1_with_a_six_character_nonce`
  - `local_db::tests::persists_game_sign_in_preference_and_daily_records_per_account_and_uid`
- 新增隔离夹具端到端测试：
  - `automatically completes and persists today's game sign-in alongside community sign-in`
  - `keeps game sign-in history isolated when the authorized account changes`

## 覆盖的验收行为

- SQLite v16 迁移新增 `game_sign_in_settings`（默认开启）与按 `(account_id, uid, beijing_day)` 主键的 `game_sign_in_records`，保存状态、奖励名称/数量、本月累计天数与更新时间。
- `MiyoushePort::game_sign_in` 复用统一米游社传输层、DS1 签名、有界 JSON 读取、`retcode`/风控分类与 `AuthGuard`；解析活动奖励文本，不请求或缓存远程图标。
- 启动器打开时自动检查当前已验证 Sky Island UID；服务报告今日已签到时不再提交，结果幂等落盘。已保存账号在进入新北京日期后重新打开启动器，会为未检查的新日期自动签到。
- 同一账号、日期仅允许一个进行中的检查；续期导致的 profile 更新不会重复发请求，旧代际结果也不会覆盖当前日期或新账号的记录。
- 「米游社」页并列展示「社区签到（米游币）」与「原神游戏签到」，游戏分区显示目标 UID、今日状态、今日奖励、本月已签天数与近 7 个北京日期。
- 重新打开启动器后从本机数据库恢复记录；移除账号后分区隐藏；切换账号后仅展示新账号与 UID 的记录。

## 范围外（由后续票覆盖）

- 独立「自动游戏签到」开关 UI、北京跨日与系统唤醒触发、超时退避重试、风控与授权失效的专门恢复按钮（#107）。
- 游玩时间、首页双签到汇总与布局回归（#108–#110）。
