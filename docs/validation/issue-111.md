# #111 Windows 实机联调与全量验收记录

验证日期：2026-12-05。固定起点：`754351b`（`main`）；换票修复复验于 `c07b6ea`（合并最新 `main`）与 `7ba5d32`（#114 换票修复）。

> 状态：**五项验收全部通过，Issue 已关闭**。真实米游社重新扫码不再返回 `-464`，社区签到与游戏签到均成功；重启留存、独立开关与手动签到已复核。

## 执行环境

| 项 | 值 |
| --- | --- |
| 操作系统 | Windows 11 专业版 26H2（10.0.26300，64 位） |
| 启动器构建 | `754351b`，`cargo run --locked`（debug，真实数据目录） |
| 数据目录 | `%LOCALAPPDATA%\Genshin-Go\launcher.sqlite3`（未设置 `GENSHIN_GO_DATA_DIR` 等测试变量） |
| 游戏目录 | `C:\Program Files\Genshin Impact\Genshin Impact Game` |
| 米哈游账号 | 真实账号，记录中脱敏为 `862****880` |
| 游戏 UID | `249****230`（天空岛 / 国服官服，记录中脱敏） |
| Windows 会话 | 控制台会话 1；启动器与 `YuanShen.exe` 均在同一会话 |

## 自动化验证

### 全量检查（`./scripts/check-windows.ps1`）

2026-12-05 在 `754351b` 上完整运行通过；修复 760 px 会话明细布局后再次运行，结果一致。换票修复合并最新 `main`（`c07b6ea`）后，在 `IannTao/114` 的 `bb38ca6` 树上再次完整运行 `./scripts/check-windows.ps1`，全部通过：

- 静态检查、Clippy（`-D warnings`）、脚本离线测试均通过。
- Rust 单元测试：`278 passed; 0 failed; 6 ignored`。
- NSH 根组件：`316 tests: 310 passed, 0 failed, 6 skipped`。
- NSH 隔离夹具：`84 tests: 84 passed, 0 failed`。

### 本次补充的自动化断言

- `account_service::tests`：新增换票请求体（`dst_token_type` 4/2、`src_token.token_type=1`）、换票响应解析（成功、类型不匹配、缺 token）、`-464`/`-5300` 停用、`-100` 授权失效、`1034` 风控分类，以及换票 Cookie 构造与非法字段拒绝的离线断言。
- `launcher::tests::home_summarizes_daily_sign_in_and_playtime_without_card_overlap`：显式加入 **760×900** 窄窗（浅色与深色）下首页三列卡片、底部预设卡片的零重叠/零溢出断言；游戏管理页 5 项指标在 **760×900** 浅色与深色下均不超出内容宽度。
- `launcher::tests::game_management_renders_playtime_history_and_the_running_row`：在真实历史 + 进行中会话存在时，补充 **760×900** 下 `playtime-section`、近 7 天概览与会话明细的宽度断言。
- `tests/.fixture/App.test.tsx` 新增 `keeps the home sign-in card in step with the MiYouShe page and its game switch`：授权成功后首页双签到卡与「米游社」页状态一致；关闭自动游戏签到并跨日后首页显示「部分已签到 / 自动签到已关闭」；手动游戏签到后首页立即恢复「双项已签到」。

## 实机验证

### 1. 真实米游社授权与游戏签到 — 通过

复验日期：2026-12-05 20:43–20:49（北京时间）。环境：Windows 11 专业版 26H2；`IannTao/114` 构建（`c07b6ea` + `7ba5d32`），`cargo build --locked` 后直接运行 `target\debug\nsh-app-genshin-go.exe`，真实数据目录 `%LOCALAPPDATA%\Genshin-Go\launcher.sqlite3`，未设置测试变量。

| 观察项 | 实际结果 |
| --- | --- |
| 已保存账号 | `862****880`，已验证 UID `249****230`（天空岛 / 国服官服） |
| 重新扫码 | 20:43 左右用真实米游社账号重新扫码并确认；界面未再出现「服务代码 -464」，授权立即生效 |
| 社区签到 | 米游社页显示「社区签到：已签到」；2026-12-05「已领取 · 30 米游币」；奖励日历列出 2026-12-05 至 2026-11-29 共 7 个北京日期 |
| 游戏签到 | 米游社页显示「今日签到成功」「本月已签 3 天」「目标角色 UID 249917230 · 天空岛（国服官服）」「今日奖励：摩拉 × 5000」 |
| SQLite 记录 | `game_sign_in_records` 当日行：`account_id=8624880`、`uid=249917230`、`beijing_day=20792`、`status=signed`、`reward_name=摩拉`、`reward_count=5000`、`month_signed_days=3`、`updated_at` 对应 2026-12-05 20:43:20 |
| 首页与米游社页一致 | 首页「米游社每日签到」卡显示「双项已签到」、绑定角色 UID 249917230（账号 8624880）、社区签到「已领取 · 30 米游币」、游戏签到「已签到 · 摩拉 × 5000（本月 3 天）」 |
| 重启留存 | 20:45:56 与 20:47:44 两次重启后，记录 `updated_at` 仍为 20:43:20；米游社页仍显示 7 个北京日期与双签到成功状态 |
| 独立开关 | 20:47 关闭自动游戏签到后重启，等待 10 秒，`game_sign_in_settings.auto_enabled=0` 且记录 `updated_at` 未变化，说明没有自动请求；界面显示「自动签到已关闭」并提供「立即游戏签到」 |
| 手动签到 | 20:48:15 点击「立即游戏签到」，记录状态变为 `already_signed`、`updated_at` 变为 2026-12-05 20:48:15，奖励与本月累计仍为「摩拉 × 5000 / 3 天」，说明手动请求可用 |
| 开关恢复 | 复核后已把自动游戏签到恢复为开启，`game_sign_in_settings.auto_enabled=1` |

证据：

- 首页双签到卡：`.scratch/issue-111-evidence/after-rescan-home.png`
- 米游社页双签到与 7 个北京日期：`.scratch/issue-111-evidence/after-rescan-miyoushe.png`
- 自动签到关闭与手动入口：`.scratch/issue-111-evidence/auto-off-manual.png`
- 手动签到后的页面：`.scratch/issue-111-evidence/manual-signed.png`
- SQLite 输出：`.scratch/issue-111-evidence/sqlite-after-rescan.txt`
- 启动日志：`.scratch/issue-111-evidence/app-startup-stderr.log`（仅字形回退警告，无签到错误）

换票修复：`src/account_service.rs::exchange` 已从旧 `get_cookie_account_info_by_s_token` / `get_l_token_by_stoken` 改为 `POST https://passport-api.mihoyo.com/account/ma-cn-session/app/exchange`：`dst_token_type=4` 换 `cookie_token`、`dst_token_type=2` 换 `ltoken`，请求体使用 Passport 盐 `JwYDpKvLj6MrMqqYU6jTKF17KNO2PXoS` 生成 DS2；保留有界 JSON 读取、retcode/风控分类、Cookie 字段校验与 `AuthGuard` 并发授权版本守卫。修复提交 `7ba5d32`。

### 2. 游玩时间：启动器拉起与外部双击启动 — 通过

启动器于 18:52:09 打开，游戏于 18:52:43 由「普通启动」拉起：

| 会话 | 开始 | 结束 | 有效秒数 | 触发方式 |
| --- | --- | --- | --- | --- |
| 1 | 18:52:44 | 19:02:58 | 614（10 分 14 秒） | 启动器「普通启动」 |
| 2 | 19:12:01 | 19:16:12 | 213（3 分 33 秒） | 资源管理器双击 `YuanShen.exe` |

- 首页运行中显示「游戏中 · 本次已玩 N 分钟（累计 N 分钟）」；游戏管理页 5 项汇总、近 7 天每日时长、会话明细（进行中与已结束行）均与 SQLite 一致。
- 退出后会话按墙钟正常结算；外部双击启动同样自动开始新会话，无需经启动器。
- 证据：`.scratch/issue-111-evidence/external-launch-game-page.png`（累计 2 次、11 分钟，含 18:52–19:02 历史会话）。

### 3. 系统睡眠/休眠恢复 — 通过（休眠）

- 前两次「睡眠」被系统在 4 秒内自动唤醒，不足以判定，未采用。
- 改用**休眠**：心跳 A 为 19:23:43、`active_seconds=59`；唤醒后心跳 B 为 19:33:53、`active_seconds=387`。
- 墙钟增量 **610 秒**，有效计时增量 **328 秒**，差额 **282 秒（4 分 42 秒）** 未计入。执行者主观估计休眠约 3～4 分钟，与排除量同量级。
- 唤醒后启动器与 `YuanShen.exe` 均存活，会话 4 继续累计；证据：`.scratch/issue-111-evidence/hibernate-game-page.png`（本次 7 分钟、累计 24 分钟、4 次）。

### 4. 不足 10 秒瞬时退出 — 通过

- 先以真实 `YuanShen.exe` 启动并保持约 15 秒后结束：生成会话 5（`19:38:11–19:38:24`、`active_seconds=15`），按规则保留并显示为「< 1 分钟」。
- 再启动同一进程并于约 2 秒后强制结束：数据库未新增会话，界面累计仍为 5 次，说明不足 10 秒的瞬时退出被过滤。
- 证据：`.scratch/issue-111-evidence/short-exit-game-page.png`（会话列表仅 5 条，含 19:38 的 15 秒会话）。

### 5. 「清空游玩记录」确认框与浅深/窄窗视觉 — 通过

确认框：

- 截图显示标题「确认清空全部游玩记录？」、按钮顺序「取消 / 确认清空」，「取消」带默认焦点样式。
- 用真实 Windows 键盘输入验证：对话框打开后直接按 **Enter**，记录数保持 1、弹窗关闭；重新打开后按 **Esc**，记录数仍为 1、弹窗关闭。
- 执行者随后误按确认，记录被清空并立即显示 0 分钟 / 0 次 / 「暂无游玩记录」，说明确认路径也真实生效；随后重新生成一条 15 秒会话用于后续布局验证。
- 原生窗口测试 `.windows/playtime.test.ts --target windows` 在本机未按预期收敛（真实键盘暂停路径直接报错），不作为通过证据；上表的 Enter/Esc 结果来自真实窗口的键盘输入。

浅色/深色与 760 px 窄窗：

- 首页浅色、深色 760×920：英雄区、双签到卡、当前数据空间、安装与系统边界、底部圣遗物预设卡片均无重叠、无横向截断。
- 游戏管理页浅色、深色 760×920：首次实机发现会话明细表在窄窗被压成逐字换行（开始/结束时间列几乎不可读）。已将会话明细改为：760 px 及以上时让「近 7 天」与「会话明细」上下堆叠，表格获得整行宽度；更窄时保留横向滚动兜底。修复后复查四个 760 px 截图，三列完整可读、无重叠、无截断。
- 相关回归断言：`game_management_renders_playtime_history_and_the_running_row` 现在断言 760×900 下两块面板上下堆叠、会话表宽度不小于 `420` 且不超出容器。
- 证据：`.scratch/issue-111-evidence/home-760-{light,dark}.png`、`home-760-{light,dark}-bottom.png`、`game-760-{light,dark}.png`。

### 6. 全量检查 — 通过

见「自动化验证」。换票修复合并最新 `main` 后再次完整运行 `./scripts/check-windows.ps1`：Rust `278 passed; 0 failed; 6 ignored`，NSH 根组件 `316 tests: 310 passed, 0 failed, 6 skipped`，NSH 隔离夹具 `84 tests: 84 passed, 0 failed`。

## 数据库证据

游戏签到表（2026-12-05 20:49 实际输出；见 `.scratch/issue-111-evidence/sqlite-after-rescan.txt`）：

```sql
SELECT account_id, uid, beijing_day, status, reward_name, reward_count,
       month_signed_days, datetime(updated_at,'unixepoch','localtime') AS updated_local
FROM game_sign_in_records ORDER BY beijing_day DESC LIMIT 10;
SELECT * FROM game_sign_in_settings;
```

```text
account_id  uid        beijing_day  status          reward_name  reward_count  month_signed_days  updated_local
8624880     249917230  20792        already_signed  摩拉         5000          3                  2026-12-05 20:48:15
singleton  auto_enabled
1          1
```

首次扫码成功后为 `status=signed`、`updated_at=2026-12-05 20:43:20`；20:48:15 手动点击「立即游戏签到」后变为 `already_signed`，奖励和本月累计不变；复核结束时自动开关已恢复为 `auto_enabled=1`。

游玩会话：

```sql
SELECT id, datetime(started_at,'unixepoch','localtime') AS started,
       datetime(ended_at,'unixepoch','localtime') AS ended,
       active_seconds, datetime(last_heartbeat_at,'unixepoch','localtime') AS heartbeat,
       closed
FROM playtime_sessions ORDER BY id;
```

截至休眠验证结束的实际输出：

```text
1  2026-12-05 18:52:44  2026-12-05 19:02:58  614  ...  1
2  2026-12-05 19:12:01  2026-12-05 19:16:12  213  ...  1
3  2026-12-05 19:16:46  2026-12-05 19:21:12  201  ...  1
4  2026-12-05 19:22:43  (进行中)              507  ...  0
```

会话 3 是 19:22 启动器被超时终止后重开时自动收口的异常中断会话：结束时间取最后一次心跳、未补算离线时段，符合设计。

随后在「清空游玩记录」确认框验证中真实确认清空，表变为 0 行；重新生成一条 15 秒会话后最终状态为：

```text
8  2026-12-05 19:44:09  2026-12-05 19:44:24  15  1
```

## 遗留说明

- 五项验收均已完成实机验证，没有未验证项。
- 应用启动日志只记录字体回退等警告，未出现签到或换票错误；签到结果以 SQLite 记录与界面显示为准。
- 本次复验使用真实账号与真实数据目录，未写入任何 Cookie/token 明文到记录或日志。

## Issue 回写

五项验收全部通过，已勾选 #111 第一条并关闭 #111；换票修复与本次复验记录随 #114 合并回 `main`，同时勾选并关闭 #114。
