# genshin-go-ui

Genshin-Go 桌面工作台的纯 UI 设计系统 crate：提供唯一权威的双主题语义色板、间距网格与断点、7 档桌面字号原语、键盘焦点与模态隔离器，以及可复用的桌面工作台基础与 UX 复合组件。

## 依赖边界

本 crate **零业务、零存储、零网络、零平台特定依赖**：

- 仅允许依赖 `nsh-core` 与 `nsh-base`；
- 禁止依赖 `genshin-go-core`、`genshin-go-workbench`、`genshin-data`、`genshin-go-proxy-protocol`；
- 禁止依赖 `reqwest`、`hyper`、`tokio`、`rusqlite`、`windows`、`winapi`、`objc2`、`cocoa`、`gtk4`、`glib`、`webkit2gtk`、`zbus`，禁止声明 `[target.*]` 平台依赖；
- 源码不得直接使用 `std::fs`、`std::net` 或 `std::process`。

`scripts/check-static.ps1` **全仓零豁免强制**校验本 crate 的依赖边界，以及全仓颜色单源（仅 `src/tokens.rs` 允许 `AdaptiveColor::rgb`）、焦点注册（仅 `src/keyboard.rs` 允许裸 `.on_press`）、胶囊圆角（仅 `crates/ui/src/` 允许 `.rounded_full()`）、业务页排版原语（禁裸 `text()` / `.text_size(px(...))`）、字面量 7 档字号白名单与 `4px` 间距网格规范。设计规范见 [DESIGN.md](../../DESIGN.md)。

## 模块

| 模块 | 职责 |
|---|---|
| `tokens` | 全仓唯一双主题 `AdaptiveColor` 语义色板（中性面、交互/危险/警告、稀有度、进度统计与成就色板）与 `Tone` 映射 |
| `spacing` | `4px` 网格步进、圆角上限（≤ `6px`）与工作台响应式断点常量 |
| `typography` | 7 档桌面字号白名单常量与语义文本构造器（含 `.tabular_nums()` 数值对齐） |
| `keyboard` | 全局 `Tab` / `Shift+Tab` / `Enter` / `Space` 焦点管理器、`with_modal_scope` 与输入注册 |
| `dialog` | 归档导入等模态/内联弹窗壳层：`modal_dialog` / `panel_dialog` 统一焦点隔离、安全 `Esc` 取消与标题/正文/动作布局 |
| `pagination` | 共享分页数学与控件：`PageWindow` / `PageState`、`page_status_text`、`pager` / `pager_status` / `pager_buttons` 与可选 `test_id` 前缀 |
| `motion` | 桌面动效时长、缓动与按压缩放令牌，并统一守卫 `reduce_motion()` |
| `components` | 工作台按钮、卡片、状态条、分段控件、开关、高危确认弹窗、空态卡、警示横幅、胶囊徽章（`pill_badge`/`reactive_tone_badge`）、状态点（`status_dot`）、进度条（`progress_bar`）与表单行原语 |
| `icons` | 统一描边（`stroke-width="2"`）的 `24x24` SVG 图标集，供导航、按钮与页内指示器复用 |

## 验证

```powershell
cargo check --locked -p genshin-go-ui
cargo clippy --locked -p genshin-go-ui --all-targets -- -D warnings
cargo test --locked -p genshin-go-ui
```
