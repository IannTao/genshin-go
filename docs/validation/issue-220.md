# #220 获取插件没有下载页面（预置插件仓库列表消失）验证记录

## 现象复现

使用隔离数据目录 `C:\Users\tyc\AppData\Local\Temp\opencode\gg-repro-103`（`GENSHIN_GO_DATA_DIR` 与 `APPDATA` 均指向临时目录）启动已安装的 1.0.3（`%LOCALAPPDATA%\Programs\Genshin-Go\Genshin-Go.exe`），经 UIA 进入「插件管理」→ 启用注入 → 点击「获取插件」。

- 对话框本身正常弹出，标题「获取插件」、说明文案与「关闭」按钮可见。
- 卡片正文区域塌陷为零高度：截图只剩标题、说明和「关闭」按钮，看不到「预置插件仓库」、资产列表、「直链导入」和「本地导入」。
- UIA 树中存在 `plugins-get-dialog`、`plugins-get-card`、`plugins-get-scroll`，但正文节点没有可见布局高度；截图见 [issue-220-before.png](issue-220-before.png)。
- 隔离日志中 GitHub API 返回 403 限流，随后 HTML 回退解析出 6 个 zip 资产，网络/仓库本身正常。

## 根因与历史结论

代码历史中从未删除「预置插件仓库」下载页面：`catalog_area`、`CatalogState` 与 `plugins-catalog-area` 自 #61 引入后一直存在。问题由 **#176（`e1964f9`）** 引入：

- 该提交为修复 760×600 下弹窗垂直溢出，给 `plugins-get-card` 加上 `.max_h(relative(1.0))`，并把 `catalog_area` / 直链 / 本地导入包进 `scroll().flex_1().min_h(px(0.0))`。
- 卡片高度是内容自适应，没有确定高度；`flex_1()` 的 `flex-basis: 0` 加上 `min_h(0)` 使滚动区在自动高度父容器里参与固有高度计算时为 0，最终整段正文被压成 0 高度，只留下标题、说明和底部关闭按钮。
- 当时新增的回归测试只断言弹窗卡片没有越过 760×600 且存在 `plugins-get-scroll` 节点，没有断言正文子节点高度或可见性，因此零高度正文也能通过。
- 后续 #181/#182/#183/#184/#200/#201 只调整文案、按钮与测试结构，未改变该布局；#194 迁移共享 HTTP 后 API 403 会回退 HTML 解析；#217 只改主窗口声明，均非根因。

## 改法

`crates/workbench/src/plugins.rs` 的 `get_plugins_dialog()`：

- 移除滚动区的 `.flex_1().min_h(px(0.0))`，改为 `.w_full().max_h(px(360.0))`，让滚动区在内容较少时按内容高度撑开、内容过多时在弹窗内滚动；外层卡片保留 `.max_h(relative(1.0))`。
- 保留原有 `plugins-get-scroll`、`plugins-catalog-area`、`plugins-asset-*` 等文案与 `test_id`。

`crates/workbench/src/plugins/tests.rs`：

- 扩充 `plugin_delete_confirmation_and_get_dialog_scroll_at_760x600`，在 760×600 下断言弹窗卡片在视口内、滚动区高度大于 0、「预置插件仓库」文案存在，且 `plugins-catalog-area`、`plugins-url-area`、`plugins-local-area` 均有正尺寸并位于卡片内，预置插件仓库落在滚动可视范围内。
- 同时修正该测试原先用 `absolute_frame` 比较弹窗卡片导致的父级偏移重复累计问题（改在模态自身坐标系断言视口适配）。

## 真机验证

使用 worktree debug 构建通过 `scripts/dev-launch.ps1 -DataDir C:\Users\tyc\AppData\Local\Temp\opencode\gg-fix-220 -NoBuild` 启动，经 UIA 进入插件管理并打开「获取插件」：

- 截图可见「预置插件仓库」标题、6 个资产（`Autopickup.zip`、`FPS.zip`、`FSR-Bridge-Plugin.zip`、`MainUICustomizer.zip`、`SkillCdDisplayPlugin.zip`、`XboxGamepadPlugin.zip`）与各自「下载安装」按钮，以及下方「直链导入」输入框；滚动区可继续下滑到「本地导入」与关闭按钮，见 [issue-220-after.png](issue-220-after.png)。
- UIA 树包含 `plugins-get-dialog`、`plugins-get-scroll`、`plugins-asset-install-0` 至 `plugins-asset-install-5`、`plugins-url-input`、`plugins-url-install`、`plugins-local-input`、`plugins-local-pick`、`plugins-local-install` 与 `plugins-get-close`。
- 同一隔离日志显示 API 403 后 HTML 回退成功加载 6 个资产。
