# #136 升级 NSH 0.9.0 验证记录

验证日期：2026-12-10。目标：把全部 `nsh-*` 依赖从 0.6.1 升到 0.9.0，逐条迁移 0.7/0.8/0.9 的破坏性改动，并复核 UI、测试与打包。

## 版本清单

| 位置 | 内容 |
|---|---|
| `Cargo.lock`（根工作区） | `nsh-base`、`nsh-core`、`nsh-engine`、`nsh-macros`、`nsh-platform-apple`、`nsh-platform-linux`、`nsh-platform-macos`、`nsh-platform-windows` 全部为 0.9.0，0.6.x 已退出 |
| `apps/desktop/Cargo.toml` | `nsh-core = "=0.9.0"`（`svg`）；Windows/Linux 平台 crate 为 `=0.9.0`、`default-features = false` 且显式启用 `webp`；macOS 平台 crate 为 `=0.9.0`、`default-features = false` |
| `crates/workbench/Cargo.toml` | `nsh-core = "=0.9.0"`（`svg`）、`nsh-base = "=0.9.0"` |
| `tests/.fixture/Cargo.toml` + 独立 `Cargo.lock` | `nsh-core = "=0.9.0"`，夹具锁文件重新生成，`nsh-base/core/macros` 均为 0.9.0 |
| `.nsh/`（nsh 生成目录，已被 `.gitignore` 忽略） | 由 0.9.0 CLI 的 `nsh check` 重建；`.nsh/rust-describe` 下 describe/host/app 全部声明 `nsh-core = "=0.9.0"`，其锁文件中的 `nsh-*` 均为 0.9.0 |
| `nsh.json` | 0.7–0.9 新增键均为可选项；本文件不含被 0.9 废弃的 `window.defaultVisible`，格式无需迁移 |

`cargo tree -d` 中不再同时出现 0.6/0.7/0.8 的 nsh crate；`cargo tree -p nsh-base` 为 0.9.0。v0.9.0 起 `nsh update` 只更新应用依赖，升级 CLI 本身改用 `nsh upgrade`（本机 CLI 已是 0.9.0）。

## 破坏性改动分类与处理

### 1. Rust 元素命名（0.8 弃用别名，0.9 删除）

0.9 移除 `element::Modal` / `element::Stack` / `element::Screen` 等旧名，Rust 与 TSX 统一为 `Dialog` / `NavStack` / `NavPage`。本仓只使用模态框，改了 5 处返回类型：

- `crates/workbench/src/achievements.rs`
- `crates/workbench/src/achievements/progress.rs`
- `crates/workbench/src/launcher/home.rs`
- `crates/workbench/src/plugins.rs`（两处）
- `crates/workbench/src/wishes/ui.rs`

`VirtualList`/`List`、`set_clipboard_text` 系列、`when`/`each`、`nsh_testing::MobilePlatform` 等改名本仓未使用，`rg` 确认无残留。`Accessibility::controls`、`TabBarItem.icon`、TextView block 对齐、`open_app_window`、RichEditor `listMarker` 等形状变化也未涉及；结构体字面量在编译期已由 `..Default::default()` 覆盖。

### 2. 组件注册变严格（0.9 引擎报错）

0.9 起同一组件被两个 UI 集注册会直接在引擎线程 panic：

```text
component `genshin_go_workbench::App` is registered twice, by two UI sets
```

旧版对此静默。`apps/desktop` 的 `genshin-go/native` 与 `crates/workbench` 的 `genshin-go/workbench` 都注册了 `App`；按 README 约定保留桌面入口的 `genshin-go/native`，删除 workbench 中重复的 `native_module`。`nsh check` 随后只生成 `.nsh/types/genshin-go/native.d.ts`。

### 3. WebP 解码特性（0.9 新特性门）

0.9 把 WebP 解码放进平台 crate 的 `webp` 特性：使用 `default-features = false` 的自定义构建必须显式开启，否则解码失败。资料库卡面与启动器图片缓存会下载并解码 CDN 的 WebP（`crates/workbench/src/image_cache.rs` 的扩展名白名单包含 `webp`），因此 Windows/Linux 平台依赖补上 `features = ["webp"]`，`Cargo.lock` 相应记录 `image` 的 `image-webp` 可选依赖。macOS 平台走系统 ImageIO，0.9 未提供该特性，保持原样。

### 4. 测试夹具语义（0.9 页面卸载）

0.9 切换侧栏页面会卸载上一页的节点（0.6 保留仍可命中的隐藏节点）。`launcher::tests::inventory_browses_searches_sorts_imports_and_keeps_per_uid_history` 原来在背包页直接按角色资料页的“切换 UID”按钮；现在补上先回到角色资料页再切换，仍是真实用户路径，断言不变。

### 5. 无头平台的指针语义（0.9 测试平台）

0.9 的 `nsh test` 在无头模式下默认把应用当成手机（`platform: "ios"`），鼠标悬停会报“a phone has no mouse to hover with”。`App.test.tsx` 里原来用 `platform: "windows"` 的 6 个用例在 0.9 无头下不挂载任何节点；它们本来就只在 Windows 上运行（`windowsTest`），因此去掉该选项，改为真实平台默认值。唯一需要鼠标悬停的“折叠侧栏 tooltip”用例显式声明 `platform: "web"`，文档规定 web 以桌面习惯启动，悬停与 tooltip 行为正常。

### 6. 未受影响/无需代码改动的条目

- 0.7 桌面窗口独立、`main_window().close()` → `quit()`：本仓由 `nsh.json` 的 `root` 驱动组件根，没有手动开窗或关闭主窗的代码。
- 0.7 `Speech`、0.8 登录会话 `nsh-oauth2`、`SegmentedControl`/`Switch`/`DateTimePicker`、`Share`：均未使用（本仓的米游社登录走 UIGF SDK 与自有端口）。
- 0.8 “无 `<Window>` 场景时关窗退出”、WebSocket 特性门、纯 Rust 构建不再编译 `nsh-updater`：纯 Rust 桌面根，无影响。
- 0.9 `nsh update`/`nsh upgrade` 角色互换、打包 `nsh package --target tui`、TSX 覆盖等 CLI 变化：只影响命令用法，已在版本清单说明。
- 0.9 两侧外观变化（Windows 灰度抗锯齿、对话框首次聚焦、告警不再压暗窗口）不删信息，交由 UI 回归与截图确认。

## 验证结果

### 全量检查

`./scripts/check-windows.ps1` 全量通过（2026-12-10 20:45，退出码 0），涵盖：

- `cargo fmt --check`、零宽字符、架构边界、工作台 UI 规范、数据目录隔离、NSH 版本/MCP 同步、文档链接等静态门禁。
- `cargo clippy --locked --workspace --all-targets -- -D warnings`。
- `cargo test --locked --lib`：core 196 通过（6 忽略），workbench 272 通过（1 忽略）。
- 游戏资料包投影、Issue 同步与子任务发布脚本离线测试。
- `nsh check` 与 `nsh test`（根项目）：32 个 TSX 用例全部通过。
- 夹具 `nsh check` 与 `nsh test`：76 个用例全部通过，含窄窗、授权、抓包、插件注入等交互。

### 打包

`./scripts/package-nightly.ps1` 退出码 0：

- `nsh package --target windows` 生成 release runner（6 分 53 秒），保留 `CARGO_PROFILE_RELEASE_*` 注入（`opt-level=s`、`lto=fat`、`codegen-units=1`、`strip=symbols`）。
- 游戏内代理 release 构建并落到 `GenshinGoAgent/GenshinGoAgent.dll`。
- 产物 `issue-136-nightly.zip` 23,122,525 字节，包含 `Genshin-Go/Genshin-Go.exe`、`Genshin-Go/GenshinGoAgent/GenshinGoAgent.dll`、`Genshin-Go/nsh/icon.ico`（157,938 字节，来自 `docs/design/icons/app-icon-master.png`）与 dxcompiler 运行库。

### UI 回归

十个页面在浅色/深色下逐页截图检查（`target/issue-136-shots/`，已被 `.gitignore` 忽略）：首页、游戏管理、米游社、角色资料、祈愿分析、背包仓库、成就管理、游戏资料库、插件管理、系统设置均完整渲染，标题、侧栏十项、页签、状态条、卡片/空状态与升级前 `docs/design/screenshots/` 的首页、系统设置、角色资料、背包仓库、米游社、游戏管理基线版式一致，没有整块内容消失。

截图工具限制需要记录：

- 0.9 在 Windows 真实目标下，NSH 测试窗口是隐藏窗口，`app.screenshot()` 取到的是空白帧；改用外部 `PrintWindow` 抓取隐藏窗口的客户区。
- 该测试宿主对 `setViewport` 只改变窗口像素尺寸，应用内布局宽度没有随之下调，因此 950×750 的“窄窗”帧仍是宽版布局被裁切，不能作为窄窗视觉结论；窄窗改由 Rust 布局单元测试覆盖：`ten_entry_sidebar_keeps_navigation_and_settings_clear_of_content`、`data_pages_reflow_controls_when_window_narrows`、`narrow_window_crops_home_landscape_first_and_keeps_ordinary_launch_usable`、`achievement_layout_keeps_columns_and_collapses_to_selector_on_narrow`、`settings_underline_tabs_stay_aligned_across_sidebar_states_and_themes`，以及夹具中 520×640 窄窗交互用例（已通过）。
- 宽版 1300×1250 帧中，角色/背包卡片行最后一列在右边缘有 1–2 像素裁切，原因是测试宿主报告的窗口宽度大于实际客户区，卡片按更大宽度撑到上限；真实 1040 点窗口（125% 缩放）下与基线一致，布局单元测试也断言了卡片换行。

## #122 的 rsa 结论

**升级到 0.9.0 后阻塞仍然存在，问题没有消失。**

把 #122 的 vendor 迁移（`vendor/auto-artifactarium` 改到 `rsa 0.10`）与本次 0.9.0 升级合并后执行 `nsh check`，仍在 nsh 生成的 `.nsh/rust-describe` 工作区失败：

```text
... quickjs-jit-stdlib v0.14.2
... nsh-js v0.9.0 -> nsh-engine v0.9.0 -> nsh-ios-app v0.9.0
versions that meet the requirements `^0.10.0-rc.19` are: 0.10.0, 0.10.0-rc.22, ...
package `quickjs-jit-stdlib` depends on `rsa` with feature `sha2` but `rsa` does not have that feature.
previously selected package `rsa v0.10.0`
... auto-artifactarium v1.4.0 -> genshin-go-workbench -> nsh-app-genshin-go -> android
failed to select a version for `rsa` which could resolve this conflict
```

nsh 0.9.0 的 `nsh-js 0.9.0` 仍固定 `quickjs-jit-stdlib 0.14.2`，后者继续要求 `rsa ^0.10.0-rc.19` 的 `sha2` 特性；`rsa 0.10.0` 正式版没有该特性。因此 #122 继续挂起，等上游 quickjs 调整依赖，或在 `vendor` 侧把 quickjs 相关路径与主工作区彻底隔离后再处理。

## 变更提交

- `eba0fd9` chore: 升级 NSH 至 0.9.0 并迁移 Dialog 命名
- `6f29e0f` test: 切回 UID 前先回到角色资料页，适配 NSH 0.9 页面卸载
- `68833b9` Merge origin/main（应用图标）
- `dab0a8a` fix: 仅由桌面入口注册 App，保留 0.9 的 WebP 解码特性
- `f2a045c` chore: 同步 WebP 特性带来的锁文件变更
- `9348484` test: 适配 NSH 0.9 无头平台语义，悬停用例改用 web 平台
- `965a57a` test: 夹具窄窗用例适配 0.9 无头平台默认值


