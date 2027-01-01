# 高保真 HTML 设计稿

Genshin-Go 各模块的 UI/UX 高保真交互预览稿。本目录只收录定稿与历史预览文件（均已随仓库纳入版本库跟踪；除 `inventory-uiux-review-v3.html` 武器类型筛选补齐「双手剑」笔误外，与原始文件字节一致），不替代规范文档；具体规范与验收标准以仓库根目录 [DESIGN.md](../../DESIGN.md) 为唯一权威。

## 打开方式

- 全部为单文件离线 HTML，**双击即可在 Edge / Chrome 中打开**，无需联网、无需构建。
- 画布为真实 `1920×1280` 宽屏尺寸，支持**浅色 / 深色双主题**切换与**「适配宽度 / 100% 原始像素」**视图切换。
- 稿内各对比方案、状态与交互演示可在页面顶部控制条直接切换。

## 轻量公共底座与页内审阅工具

`docs/design/shared/` 收纳跨页面复用的零构建公共底座，`sample-home.html` 以相对路径引用它，页面自身只保留轻量结构与业务数据：

```
docs/design/
├─ shared/
│  ├─ gg-tokens.css     # 浅/深双主题令牌（严格作用域到 .gg-host/.gg-window）与纯平原语
│  ├─ gg-shell.js       # window.GGDesign：控制条、1920×1280 等比缩放舞台、顶栏通知中心、可折叠侧栏、SVG 图标表
│  ├─ gg-review.css     # 页内审阅浮层、编号角标、侧置面板与复制回退弹框
│  └─ gg-review.js      # 点选批注、临时改文案、布局轻调参、Markdown 清单与 localStorage 草稿
├─ tools/
│  └─ bundle-inline.mjs # 零依赖单文件打包与合规校验
└─ sample-home.html     # 轻量首页样板（约 16 KB，引用 ./shared/*）
```

### 打开 `sample-home.html` 并审阅

1. 双击 `sample-home.html`（`file://` 离线直开），顶部控制条可切换**浅色 / 深色**、**适配宽度 / 100% 原始像素**，顶栏铃铛展开 `384px` 通知中心。
2. 点击控制条右侧**「审阅批注」**开启审阅模式（默认收起、零干扰）。鼠标悬停画布元素显示发丝高亮框与中文位置标签，点击即选中并在右侧展开侧置面板。
3. 在侧置面板中可：
   - **编号批注**：填写修改意见并保存，画面固定显示纯平编号角标；列表支持定位、编辑、删除。
   - **文案编辑**：选中含直接文本节点的元素后实时替换画面文字，自动记录 `原文 → 新文案` 差异。
   - **轻调参**：实时调整内边距、间距、字号（11–30px）、圆角（0–6px）、网格列数（保持默认 / 1–4 列）与临时显隐；每项改动记录 `原值 → 新值` 并支持单条还原（隐藏元素可在修改记录里一键恢复显示）。
   - **一键复制修改清单**：生成包含页面名、主题、编号批注、文案修改与布局参数调整的 Markdown；优先写入剪贴板，受限时弹出可全选文本框供 `Ctrl+C`。
   - **清空全部**：需二次确认，恢复全部临时文案、样式与显隐并清除角标与本地草稿。
4. 草稿按页面名自动存入 `localStorage`（受隐私模式等限制时静默降级），刷新后自动恢复。

### 打包为单文件演示副本

在仓库根目录执行（输出路径请使用聊天 scratch 目录或新的文件名，避免覆盖既有稿件）：

```powershell
node docs/design/tools/bundle-inline.mjs docs/design/sample-home.html <output.html>
```

打包器将 `./shared/` 的样式与脚本内联为单文件，并逐项校验：体积小于 512 KB、无整屏高度单位、无外链 URL、无图片标签、无根选择器覆盖宿主变量、无投影类声明、内联脚本通过 `vm.Script` 语法检查；全部 PASS 才会写出输出。

### 两档协作方式

- **新页面 / 大改版**：引用 `shared/gg-tokens.css`、`shared/gg-review.css`、`shared/gg-shell.js`、`shared/gg-review.js`，页面只保留结构模板与业务数据（目标 `< 35 KB`）；用页内审阅工具收集批注与轻调参，再导出 Markdown 修改清单交付；需要单文件分发时用 `bundle-inline.mjs` 生成副本并保留校验 PASS。
- **小微调局部补丁**：不重构公共底座、不复制 150 KB 单文件外壳，直接在目标页面最小范围内修改对应结构/文案/样式，或把审阅面板导出的 Markdown 清单作为局部补丁依据；若调整涉及公共令牌或壳层行为，才修改 `shared/` 并回归 `sample-home.html`。顶层 13 份已定稿单文件、`sample-home.html` 样板、`shared/`、`tools/` 与 `archive/` 历史稿均已纳入 git 跟踪（除上述 `inventory-uiux-review-v3.html` 笔误修正外保持原字节不变）。

## 最新定稿一览

顶层目录收录各模块当前采用的 13 份最新定稿预览稿：

| 模块 | 预览稿 | 采用方案 | 关键定稿规则摘要 | 对应 Issue |
|---|---|---|---|---|
| 全站动效与手感 | [motion-feel-upgrade-v1.html](./motion-feel-upgrade-v1.html) | 统一动效方案 · 交互审计 | 按压微反馈、触发源锚定浮层与 Tooltip、可打断弹窗/抽屉、就地展开折叠、拖动排序临界阻尼弹簧归位、频率闸门 0ms 红线；`ui/design/motion.ts` 预设与 NSH 0.10.1 API 映射 | `#309` |
| 基础共享原语 | [primitives-shadcn-upgrade-v1.html](./primitives-shadcn-upgrade-v1.html) | 路线 B（ELY NSH Shadcn） | 步骤指示器、按钮族、开关与选择控件、状态徽标、输入框与下拉、进度条、对话框、浮层提示、页签折叠面板、表格指标格的统一原语对照 | `#299` / `#300` |
| 首页 Home | [home-uiux-plan-c-v3.html](./home-uiux-plan-c-v3.html) | 方案 C · v3 | 通知中心、游玩时间、每日签到、当前数据空间、圣遗物预设与游戏内代理 | `#297` |
| 首页实时便签 | [home-daily-note-v1.html](./home-daily-note-v1.html) | 方案 1 · v1 | 首页常驻实时便签与详情；**实时便签「砺行修远常驻绝不隐藏」** | `#310` |
| 账号管理 Account | [account-uiux-plan-b-v5.html](./account-uiux-plan-b-v5.html) | 方案 B · v5 | 米游社授权、数据概览、游戏 UID 数据空间、社区与游戏签到；含 `#0118` 步骤点 | `#298` |
| 游戏管理 Game | [game-uiux-plan-a-v2.html](./game-uiux-plan-a-v2.html) | 方案 A · v2 | 定位已有游戏目录、全新下载国服官服、游玩时间、增量更新、校验并修复游戏文件；修复目录失效重复警告 | `#301` |
| 祈愿分析 Wishes | [wishes-uiux-review-v3.html](./wishes-uiux-review-v3.html) | 参考图优化版 · v3 | 拖动排序、大图行高与 `up!` 卡片；四池切换、抽卡明细、清空确认与 UIGF 导入归属 | `#302` |
| 已拥有角色 Profile | [profile-uiux-review-v3.html](./profile-uiux-review-v3.html) | 参考图与全配图 · v3 | 角色详情 3 排 + 5 列圣遗物；武器、天赋、养成与圣遗物全配图 | `#303` |
| 背包仓库 Inventory | [inventory-uiux-review-v3.html](./inventory-uiux-review-v3.html) | 方案 A · v3 | **武器/圣遗物无元素筛选**、**自定义带图套装下拉**、全配图 | `#304` |
| 成就管理 Achievements | [achievements-uiux-review-v2.html](./achievements-uiux-review-v2.html) | 方案 A · v2 | 三段式合辑工作台；**委托任务筛选使用显式布尔标记**（AC-06），安全 UIAF 导入 | `#305` |
| 游戏资料库 Encyclopedia | [encyclopedia-uiux-review-v1.html](./encyclopedia-uiux-review-v1.html) | 方案 A · v1 | 主从（master-detail）资料库工作台：分类筛选、条目列表与详情 | `#306` |
| 插件管理 Plugins | [plugins-uiux-review-v3.html](./plugins-uiux-review-v3.html) | 方案 A · v3 | 分栏控制台与自适应设置、启动加载记录与权限边界；**无插件搜索框、无占位图标框** | `#307` |
| 系统设置 Settings | [settings-uiux-review-v1.html](./settings-uiux-review-v1.html) | 方案 B · v1 | **方案 B 纯配置页，无占位图标框**；外观与界面、启动与窗口、数据与缓存、应用更新等分区 | `#308` |

## 历史归档

[archive/](./archive/) 收纳 16 份历史演进版本，保留全部早期探索，不丢失任何设计过程稿：

| 文件 | 说明 |
|---|---|
| [home-uiux-review-v1.html](./archive/home-uiux-review-v1.html) | 首页逐条优化与方案对比 v1 |
| [home-uiux-plan-c-v2.html](./archive/home-uiux-plan-c-v2.html) | 首页方案 C v2（去横幅 + 顶栏通知中心） |
| [account-uiux-review-v1.html](./archive/account-uiux-review-v1.html) | 账号管理诊断与对比 v1 |
| [account-uiux-plan-b-v2.html](./archive/account-uiux-plan-b-v2.html) | 账号管理方案 B v2 |
| [account-uiux-plan-b-v3.html](./archive/account-uiux-plan-b-v3.html) | 账号管理方案 B v3 |
| [account-uiux-plan-b-v4.html](./archive/account-uiux-plan-b-v4.html) | 账号管理方案 B v4（签到克制绿图标版） |
| [game-uiux-review-v1.html](./archive/game-uiux-review-v1.html) | 游戏管理诊断与方案对比 v1 |
| [wishes-uiux-review-v1.html](./archive/wishes-uiux-review-v1.html) | 祈愿分析逐条诊断与对比 v1 |
| [wishes-uiux-review-v2.html](./archive/wishes-uiux-review-v2.html) | 祈愿分析参考图骨架优化版 v2 |
| [profile-uiux-review-v1.html](./archive/profile-uiux-review-v1.html) | 已拥有角色诊断与对比 v1 |
| [profile-uiux-review-v2.html](./archive/profile-uiux-review-v2.html) | 已拥有角色参考图高保真 v2 |
| [inventory-uiux-review-v1.html](./archive/inventory-uiux-review-v1.html) | 背包仓库诊断与对比 v1 |
| [inventory-uiux-review-v2.html](./archive/inventory-uiux-review-v2.html) | 背包仓库去元素筛选 + 圣遗物套装筛选 v2 |
| [achievements-uiux-review-v1.html](./archive/achievements-uiux-review-v1.html) | 成就管理对比预览 v1 |
| [plugins-uiux-review-v1.html](./archive/plugins-uiux-review-v1.html) | 插件管理诊断与对比 v1 |
| [plugins-uiux-review-v2.html](./archive/plugins-uiux-review-v2.html) | 插件管理对比预览 v2 |

## 阶段性审计证据

- [filter-toolbar-audit.md](./filter-toolbar-audit.md)：`#330` 筛选 / 工具栏迁移的阶段性审计矩阵与批次记录，**仅作阶段性证据与追踪依据，不作为 agent 默认规则源**；现行 UI 规范与门禁以 [DESIGN.md](../../DESIGN.md) 与 `scripts/check-static.ps1` 为准。

> 规范与验收标准仍以仓库根目录 [DESIGN.md](../../DESIGN.md) 为唯一权威；本目录仅作设计过程与视觉参考存档。
