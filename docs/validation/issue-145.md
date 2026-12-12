# #145：「资料库」v3 热更新入口与「关于」5 项致谢验证记录

验证日期：2026-12-12。目标：确认「系统设置 → 资料库」的版本、手动检查与后台热更新共用 `encyclopedia-v3` 通道，并确认「系统设置 → 关于」的 5 条开源许可 / 数据致谢在浅色 / 深色 × 展开 / 仅图标 4 种外观与 760 / 1040 两种宽度下完整可见。

## 「关于」4 形态与 5 条致谢

入口：`系统设置 → 关于 → 开源许可与数据致谢`。设计稿 `docs/genshin-go.fig` 的 4 个「关于」画板同步扩充为 5 条。

| 外观 | 宽度 | 5 条可见 | 右边界 | 条目重叠 | `test_id` |
| --- | --- | --- | --- | --- | --- |
| 浅色 / 展开 | 1040 | 是 | 未越界 | 无 | 唯一 |
| 深色 / 仅图标 | 1040 | 是 | 未越界 | 无 | 唯一 |
| 深色 / 仅图标 | 760 | 是 | 未越界 | 无 | 唯一 |
| 浅色 / 展开 | 760 | 是 | 未越界 | 无 | 唯一 |

条目与标签：

- `theBowja/genshin-db`：`MIT License`
- `SnapHutaoRemasteringProject/Snap.Metadata`：`MIT License`
- `frzyc/genshin-optimizer`：`MIT License`
- `DimbreathBot/AnimeGameData`：`数据致谢`，不标注 MIT
- `auto-artifactarium`：`MIT License`

界面只展示玩家可读的项目名与中文说明，不出现 `goodKey`、内部 ID、`SQLite`、`DPAPI`、缓存 / 懒加载等开发术语。每个条目与许可标签都有独立 `test_id`（`about-license-*` / `about-license-*-badge`），`LayoutHarness` 在 4 种形态切换后会再次校验无重复。

## 资料库 v3 更新路径

「资料库」的当前资料版本、当前来源、上次检查与手动「检查更新」读取同一个 `Encyclopedia` 快照；启动时的自动检查也调用同一 `Encyclopedia::refresh()`，下载地址固定为版本化资产 `encyclopedia-v3.json`。

`crates/core/src/encyclopedia/tests.rs` 新增本地回环夹具，真实启动 `127.0.0.1` HTTP 服务并走生产 `reqwest` 下载路径：

1. **成功**：回环返回重标为 `9.9-loopback` 的合法资料包。刷新后来源切到「在线更新」、版本与检查时间同步、`revision` 加一，`encyclopedia-v3.json` 缓存同时写入新包。
2. **坏包**：回环返回 `{"format":"broken"}`。校验失败后快照与缓存字节保持不变，界面提示「新资料包暂时不可用，已继续使用本地缓存（版本 7.2）。」。
3. **超时**：回环接受连接但保持静默，客户端以 250 ms 超时退出。快照与缓存字节保持不变，界面提示「检查更新超时，请稍后再试，已继续使用本地缓存（版本 7.2）。」。

坏包与超时的详细原因只写入日志，玩家提示不再暴露 SHA-256、传输错误等内部术语；旧缓存始终可用。

## 验证命令

```powershell
cargo test --locked --lib encyclopedia::tests
cargo test --locked --lib about_page_lists_five_license_entries_in_every_appearance_form
./scripts/check-windows.ps1 -OnlyNsh -Filter "rebuilds Settings"
```

结果：

- `encyclopedia::tests`：26 passed / 1 ignored（`published_release_asset_refreshes_from_the_network` 需真实网络，保持 ignored）。
- `about_page_lists_five_license_entries_in_every_appearance_form`：1 passed。
- `rebuilds Settings …`：1 passed（首次构建无头测试宿主约 9 分钟，用例本身 804 ms）。
- `cargo clippy --locked --workspace --all-targets -- -D warnings`：通过。

全量门禁与本地合并另在合并前窗口执行；本记录只覆盖 #145 的针对性验证。
