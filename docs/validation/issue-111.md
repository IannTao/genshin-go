# #111 Windows 实机联调与全量验收记录

验证日期：2026-12-05。固定起点：`754351b`（`main`）。

> 状态：**未完成，保持 Issue 打开**。四类游玩时间与界面项已完成或进行中；换票链路修复已合入待复验分支并通过全量检查，但真实扫码授权仍未执行，尚未验证授权成功后的双签到状态、奖励、本月累计与重启留存，因此不勾选该项、不关闭 Issue。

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

2026-12-05 在 `754351b` 上完整运行通过；修复 760 px 会话明细布局后再次完整运行，结果一致：

- 静态检查、Clippy（`-D warnings`）、脚本离线测试均通过。
- Rust 单元测试：`275 passed; 0 failed; 6 ignored`。
- NSH 根组件：`313 tests: 307 passed, 0 failed, 6 skipped`。
- NSH 隔离夹具：`84 tests: 84 passed, 0 failed`。

### 本次补充的自动化断言

- `launcher::tests::home_summarizes_daily_sign_in_and_playtime_without_card_overlap`：显式加入 **760×900** 窄窗（浅色与深色）下首页三列卡片、底部预设卡片的零重叠/零溢出断言；游戏管理页 5 项指标在 **760×900** 浅色与深色下均不超出内容宽度。
- `launcher::tests::game_management_renders_playtime_history_and_the_running_row`：在真实历史 + 进行中会话存在时，补充 **760×900** 下 `playtime-section`、近 7 天概览与会话明细的宽度断言。
- `tests/.fixture/App.test.tsx` 新增 `keeps the home sign-in card in step with the MiYouShe page and its game switch`：授权成功后首页双签到卡与「米游社」页状态一致；关闭自动游戏签到并跨日后首页显示「部分已签到 / 自动签到已关闭」；手动游戏签到后首页立即恢复「双项已签到」。

## 实机验证

### 1. 真实米游社授权与游戏签到 — 阻塞

| 观察项 | 实际结果 |
| --- | --- |
| 已保存账号 | `862****880`，已验证 UID `249****230`（天空岛 / 国服官服） |
| 当日数据库记录 | `game_sign_in_records`：`beijing_day=20792`、`status=authorization`、`updated_at` 对应 2026-12-05 16:06 |
| 重新扫码 | 手机米游社扫码并确认后，界面显示「正在续期米哈游账号：8624880」，随后报 **「米游社服务失败（服务代码 -464）」**；两次重试结果一致 |
| 双签到状态 / 奖励 / 本月累计 | **未能进入成功态，未验证** |
| 重启后近 7 日留存 / 独立开关 | 自动化夹具已覆盖；本次真实授权阻塞，未做真实数据复核 |

原因定位：`src/account_service.rs::exchange` 在扫码确认后仍调用 `get_cookie_account_info_by_s_token` / `get_l_token_by_stoken` 这一组 `stoken → cookie_token` 换票接口。米哈游自 2026-11-20 起停用该旧接口，服务端返回 `-464`。本地证据：`.scratch/issue-111-evidence/miyoushe-464.png`。这是产品侧上游接口变更，不是账号或扫码操作问题；需要单独修复换票链路后重新执行本项验收。

#### 修复进展（2026-12-05，待真实扫码复验）

- 已在 #114 分支将换票改为 `POST https://passport-api.mihoyo.com/account/ma-cn-session/app/exchange`：`dst_token_type=4` 换 `cookie_token`、`dst_token_type=2` 换 `ltoken`，请求体 `{"dst_token_type":…,"mid":…,"src_token":{"token":…,"token_type":1}}` 使用 Passport 盐 `JwYDpKvLj6MrMqqYU6jTKF17KNO2PXoS` 生成 DS2；保留有界 JSON 读取、retcode/风控分类、Cookie 字段校验与 `AuthGuard` 并发授权版本守卫。代码提交 `7ba5d32`，并已合并当时最新 `main`（`c07b6ea`，含本记录与 #111 窄窗修复）。
- 合并后完整运行 `./scripts/check-windows.ps1` 通过：Rust `278 passed; 0 failed; 6 ignored`；NSH 根组件 `316 tests: 310 passed, 0 failed, 6 skipped`；NSH 隔离夹具 `84 tests: 84 passed, 0 failed`。
- 无凭据实网探测（伪造 `stoken`、不触碰真实账号）返回 `HTTP 200 {"retcode":-100,"message":"登录状态失效，请重新登录"}`，不再是旧接口的 `-464`，说明新换票地址、请求体与 DS2 签名已被服务端接受。
- 仍需老板用真实米哈游账号重新扫码确认；在真实验证通过前，本项保持未勾选，Issue #111 与 #114 均保持打开。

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

见「自动化验证」。空间布局修复后再次完整运行 `./scripts/check-windows.ps1`，结果见下方最终计数。

见「自动化验证」。

## 数据库证据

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

## 未验证项与阻塞

- **游戏签到实机联调**：被 `-464` 阻塞，需修复 `stoken → cookie_token` 换票链路后重新执行；在此之前不得勾选 #111 第一条验收项，也不关闭 Issue。
- 其余四项（启动器/外部启动计时、睡眠/休眠排除与 < 10 秒过滤、清空确认框与 760 px 浅深主题、全量检查与记录归档）已完成实机验证。

## Issue 回写

本次不关闭 #111。已勾选并回写通过的第 2–5 条验收项；第 1 条保持未勾选，待 `-464` 修复后重新执行真实授权、双签到状态、奖励与本月累计、重启留存和独立开关复核，再关闭 Issue。
