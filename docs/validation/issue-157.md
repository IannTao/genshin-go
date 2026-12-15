# #157「更新」页签接入应用更新状态验证记录

验证日期：2026-12-12。目标：把已合入的应用自动下载（#155）与安装/回滚（#156）状态机接入「系统设置 → 更新」页签，只消费 `app_update` 暴露的状态与命令。

## 页签结构

「系统设置」保持四个页签：常规、更新、资料库、关于。

- 应用更新卡
  - 当前版本（`nsh/app.json`，开发环境回退 `CARGO_PKG_VERSION`）。
  - 更新通道：稳定版 / 体验版。切体验版前弹一次确认，说明可能不稳定、切回稳定版要等版本追上。
  - 应用自动检查开关（`updates.app.auto_check`，默认开启）。
  - 状态行、下载进度与取消、更新说明折叠、安装/退出后安装、忽略此版本、失败重试或打开发布页。
- 版本回滚卡：仅在 `updates/state.json` 同时记录 `previous_version` 与 `rollback_path` 时显示，二次确认后走 #156 的回滚入口。
- 游戏资料包卡：保留 S2 在「资料库」的自动检查开关与手动检查入口，本页只放说明，不再提供第二个资料包下载按钮。

## 状态映射（内部状态 → 玩家文案）

| `UpdatePhase` | 附加状态 | 状态行文案 |
| --- | --- | --- |
| `Idle` | 无 `last_check_at` | 尚未检查更新 |
| `Idle` | 有 `last_check_at` | 上次检查：YYYY-MM-DD HH:MM |
| `Checking` | — | 正在检查更新… |
| `UpToDate` | `skipped_version == version` | 已跳过版本 `<version>` |
| `UpToDate` | 其他 | 已是最新版本 |
| `Available` | 有 `total_bytes` | 发现新版本 `<version>`（`<size>`） |
| `Downloading` | — | 正在下载更新 `<version>` + 8px 进度条与取消 |
| `Ready` | — | 版本 `<version>` 已下载，重启后更新 + 立即重启并更新 / 退出后安装 / 忽略此版本 |
| `Installing` | — | 正在退出并安装更新… |
| `Done` | — | 更新已完成。 |
| `Failed` | 目录不可写 / 不支持应用内更新 | 更新未完成 + 打开发布页 |
| `Failed` | 其他类型化失败 | 更新未完成 + 对应提示（检查/下载超时、更新信息无效、磁盘空间不足、文件读写失败等；#194 起由类型化错误映射生成） |

失败提示不展示 manifest、签名、哈希、补丁或下载清单字段，只给出玩家能执行的动作。

## 测试覆盖

- `App.test.tsx`：`drives the Updates tab through ready, skipped, failed and up-to-date states`
  - 环境由 `scripts/check-windows.ps1` 注入：`GENSHIN_GO_APP_UPDATE_APPLY=noop`、`GENSHIN_GO_APP_UPDATE_AUTO_CHECK=off`，应用更新列表与资产由该脚本启动的临时本地回环 HTTP 夹具按「有效包 → 坏包 → 504 超时 → 已是最新」返回（[#194](https://github.com/IannTao/genshin-go/issues/194) 起不再使用生产包内夹具环境变量）。
  - 覆盖初始状态、下载完成待重启、更新说明展开、忽略版本、坏包失败、超时失败、已是最新、体验版确认与取消、通道切回、自动检查开关。
- `launcher::tests::update_tab_cards_fit_wide_narrow_themes_and_sidebar_states`（`LayoutHarness`）
  - 种子状态：`ready` + 下载包 + 回滚包 + 7 行更新说明。
  - 4 页签几何、760×720 窄窗与 1040×900 宽窗、浅色/深色 × 展开/仅图标，全部 `update-*` 与 `settings-*` 节点不越出视口。
  - 状态行、安装按钮、更新说明折叠、回滚入口与二次确认弹窗可见。

## 门禁

- `cargo test --locked --lib`：337 passed / 1 ignored。
- `cargo clippy --locked --workspace --all-targets -- -D warnings`：通过。
- `./scripts/check-static.ps1`：通过。
- `./scripts/check-windows.ps1 -OnlyNsh -Filter "drives the Updates tab"`：`nsh check` 与目标测试通过。

PR：https://github.com/IannTao/genshin-go/pull/171

提交：`7622003`（验证记录补充提交见 PR 最新 sha）。

完整 `check-windows.ps1` 按新流程交由 PR 的 `Windows checks`，本地不再跑全量。
