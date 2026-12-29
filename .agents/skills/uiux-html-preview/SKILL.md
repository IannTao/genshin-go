---
name: uiux-html-preview
description: >-
  Genshin-Go 高保真可交互 HTML 预览稿规范：基于 docs/design/shared/ 轻量公共底座（内置默认收起的
  「审阅批注 & 轻调参」工具条），锁定内部 1920×1280 画布、浅/深双主题、适配宽度/100% 原始像素切换，
  用 bundle-inline.mjs 打包单文件供聊天内嵌；区分大改版与小微调两档协作，定稿归档到 docs/design/。
  用于编写或修改任何 UI/UX 预览稿、打包内嵌、按批注做局部补丁时加载。
metadata:
  workdir: .
  shared_base: docs/design/shared/
  bundler: docs/design/tools/bundle-inline.mjs
  live_sample: docs/design/sample-home.html
  companions: genshin-go-ui-rules
  position: 设计阶段预览稿工作流补充；规范与验收标准唯一权威仍是 DESIGN.md、ui/design/tokens.ts、GLOSSARY.md 与 nsh-design-guides
---

# 高保真可交互 HTML 预览稿

前置：加载 [genshin-go-ui-rules](../genshin-go-ui-rules/SKILL.md)。本 skill 规定「怎么把预览稿做对」，唯一真源是仓库里的 `docs/design/shared/` 与 `docs/design/sample-home.html`；先读 `sample-home.html`（约 16 KB）与 `docs/design/README.md` 再动手，不要另起一套 CSS/JS 壳。规范与验收标准的唯一权威仍是仓库根目录 [DESIGN.md](../../../DESIGN.md)、[ui/design/tokens.ts](../../../ui/design/tokens.ts)、[GLOSSARY.md](../../../GLOSSARY.md) 与 [nsh-design-guides](../nsh-design-guides/SKILL.md)（含 [motion-gate.md](../nsh-design-guides/references/motion-gate.md)）；本 skill 不另立色板或数值。若当前分支尚无 `docs/design/shared/`、`docs/design/README.md` 等设计产物，先从 owner / 设计侧确认所在分支，不要凭空新建外壳。

## 两档协作方式（先分档）

### A. 新页面 / 大改版（默认档）

引用公共底座，页面只保留结构模板与业务数据（目标 `< 35 KB`）：

```html
<link rel="stylesheet" href="./shared/gg-tokens.css">
<link rel="stylesheet" href="./shared/gg-review.css">
...
<template id="ggXxxTemplate"> 页面内容（带 data-gg-label 中文标签） </template>
<div id="ggPreviewRoot"></div>
<script src="./shared/gg-shell.js"></script>
<script src="./shared/gg-review.js"></script>
<script>
  var template = document.getElementById('ggXxxTemplate').innerHTML;
  var content = template.replace(/\{\{icon:([a-zA-Z0-9]+)\}\}/g, function (_, name) {
    return (window.GGDesign.icons && window.GGDesign.icons[name]) || '';
  });
  window.GGDesign.mount({ /* 见下 */ content: content, onNavigate: fn, onReady: fn });
</script>
```

公共底座文件（`docs/design/shared/`）：

| 文件 | 作用 |
| --- | --- |
| `gg-tokens.css` | 浅/深双主题令牌（严格作用于 `.gg-host[data-theme]` 与 `.gg-window[data-theme]`）与纯平原语：`.gg-card` / `.gg-btn` / `.gg-pill` / `.gg-check-positive` / `.gg-hairline` / `.gg-segmented` / `.gg-progress-track` / `.gg-fs-11..30` / `.gg-r2/4/6` / `.gg-grid-2` / `.gg-tabs` / `.gg-selectable` / `.gg-switch` / `.gg-drawer` / `.gg-modal-*` / `.gg-notif-*` 等 |
| `gg-shell.js` | `window.GGDesign`：控制条、真实 1920×1280 舞台与等比缩放、48px 顶栏、通知中心、可折叠 212/72 侧栏、SVG 图标表 `GGDesign.icons`、`confirm`/`showToast` 等 |
| `gg-review.css` / `gg-review.js` | 页内审阅工具：悬停高亮、点选、编号批注、实时改文案、轻调参、Markdown 修改清单、localStorage 草稿 |
| `tools/bundle-inline.mjs` | 零依赖单文件打包与合规校验（全 PASS 才写出） |

`GGDesign.mount(config)` 配置键：

- `mount`（选择器/节点）、`kicker`、`title`、`subtitle`、`brand`（默认 Genshin-Go）、`pageName`（审阅草稿与导出清单的页面名）
- `initialTheme: 'light' | 'dark'`、`initialZoom: 'fit' | 'native'`（适配宽度 / 100% 原始像素）
- `sidebarCollapsed`、`activeNav`、`nav`（缺省用内置导航）、`account: { name, statusTitle, subtitle, tone, initial }`、`notifications: [{ id, tone, title, message, time, unread }]`
- `content`（HTML 字符串）、`onNavigate(key, ctx)`、`onReady(ctx)`
- `ctx` 主要能力：`ctx.shell` / `ctx.win`（查询节点）、`ctx.showToast(msg, actionLabel?, onAction?)`、`ctx.openNotif()`、`ctx.confirm({ title, description, confirmLabel, cancelLabel, trigger })`（返回 Promise）。现成实现见 `sample-home.html` 的 `onReady` 片段。

### B. 小微调（局部补丁档）

- 不重构公共底座、不复制或重写 150 KB 单文件外壳、不重跑全量摸底。
- 直接在目标预览稿最小范围修改对应结构/文案/样式，或把审阅面板导出的 Markdown 修改清单当补丁依据逐条落。
- 仅当改动涉及公共令牌、控制条/缩放/审阅壳层行为时，才改 `shared/` 并回归 `sample-home.html` 与打包校验。
- 顶层 13 份已定稿单文件与 `archive/` 历史稿保持原字节不变（owner 明确要求出新版时生成新文件，旧版保留/进 archive）。

## 画布、主题与缩放（硬要求）

- **真实 1920×1280**：内部应用舞台由 `gg-shell.js` 锁定为 1920×1280；外层等比缩放适配聊天窗口宽度，控制条固定提供「**适配宽度 / 100% 原始像素**」切换与浅/深主题切换。不得用 `100vh`/`100vw` 等整屏单位破坏比例（打包器会校验 `100vh`）。
- **双主题令牌**：浅色 = 原神标准米色 + 琥珀金（owner 2026-12-28 方案 1）；深色 = 冷石板（不变）。新页面只用 `gg-tokens.css` 变量/类（`--gg-*`），不写死新的十六进制色板；必要时先补公共令牌并回归样板。
- 顶栏 48px、侧栏 212px/收起 72px（由公共底座提供）；页面内不要重画窗口外壳、顶栏或侧栏。
- 默认主题 `light`、默认缩放 `fit`。

## 视觉与内容硬规则（对照仓库 DESIGN.md / GLOSSARY.md / nsh-design-guides）

- **路线 B 纯平**：1px 发丝边、圆角只用 2/4/6（胶囊 999 仅在现成语义类里）、**零投影**（禁 `box-shadow`/`drop-shadow`）；三层容器语义 `PAPER → Card → SURFACE/CONTROL/SUBTLE_CELL_BG` + Hairline，禁卡套卡；选中只用 `navActiveBg + navActiveInk` 表面（`.gg-selectable`/`.gg-tab` 等），禁前缘竖条/单侧边框。
- **字号与排版**：7 档字号 `30/20/16/14/13/12/11px`（`.gg-fs-*`），字重 600/500/400，4px 网格，正文 13/14px，无负字距，数字/时间/UID/统计加 `font-variant-numeric: tabular-nums`。
- **主次操作**：同一视口/同一决策组最多 **1 个实心主按钮**；展开内联编辑卡/空态主 CTA/结果卡时，顶栏主按钮必须降级（如 `secondary` / 普通 `.gg-btn`）；独立动作放行内，不许按钮/输入框铺满整行（搜索下拉结果用 `grid` auto-fill 或限宽，不 `flex:1` 拉成整行）。
- **Copy gate（零解释性废话）**：不复读标题的副标题；不教操作（「点击后可…」「开启后将…」删）；不泄露内部技术词（缓存/懒加载/UID 隔离/折叠默认值/开发主机等）；空态 = 简明原因 + 唯一主 CTA；不放口号/教程段；文案用 `GLOSSARY.md` 规范中文玩家用语。
- **有图必显（owner 2026-12-26 全站规则）**：凡展示角色、圣遗物、武器、天赋、命座、养成材料、经验书、摩拉等游戏物品，**必须同步展示对应物品图位**（角色立绘/头像、圣遗物 5 部位、武器图、天赋/命座图标、材料图标等）；数据卡、推荐表、对比行、图标格均适用。元素筛选统一用**七元素图标**替代纯文字名称；背包/武器稿规则：武器/圣遗物无元素筛选。
  - 预览稿限制见下方打包校验：用随文档内联 SVG / CSS 图位刻画物品图（与官方图位同尺寸、同圆角槽位），并在交付说明标注实装由 `ProfileIcon`/`ImageCache` 加载真实官方图；实装验收必须看到真实官方图。
- **图标与装饰**：只用 `GGDesign.icons` 或同风格 Lucide `stroke-width=2` 线性 SVG；禁 emoji、字符伪图标、彩色装饰图标壳、生图插画、横幅大图（首页已去横幅）。禁用「≥3 块各自加框/灰底填充白卡」「重复状态胶囊」「正文广泛 600+ 粗体」「≥3 个装饰性彩底图标圆壳」等模板感套路，确属业务必需须在交付说明写理由。
- **五态与状态**：设计稿至少覆盖正常态 + 关键状态（空态/编辑态/展开态/弹层/错误/只读等）；每屏可三秒说清主角、当前状态、唯一主动作。
- **动效**：仅按 Motion Inventory 频率闸门加戏（键盘、100+/天、功能数据路径 0ms；常规 <300ms；浮层 150–250ms 且退场更快；`ease-out`，禁 `ease-in`、`scale(0)`；按压 `scale(0.97)` / 图标 `0.95` 100–160ms；尊重 `reduce_motion()`）。预览稿以静态高保真为主，必要交互用轻量脚本演示可打断/就地展开，不引入外链动画库。

## 页内审阅工具条（默认收起，零干扰）

控制条右侧「审阅批注」按钮开启；交付时在消息里提示 owner 可以直接在稿内批注：

1. 点选画布元素 → 右侧侧置面板：**编号批注**（定位/编辑/删除，画面固定编号角标）、**文案编辑**（选中含直接文本节点的元素实时替换，记录 `原文 → 新文案`）、**轻调参**（内边距、间距、字号 11–30px、圆角 0–6px、网格列数 1–4 列、临时显隐，记录 `原值 → 新值`，单条还原）、**一键复制修改清单**（Markdown：页面名 + 主题 + 编号批注 + 文案修改 + 布局参数调整；剪贴板受限时弹文本框）、**清空全部**（二次确认）。
2. 草稿按 `pageName` 存入 `localStorage`（受限时静默降级）；每个可点选元素建议写 `data-gg-label="中文位置标签"`。
3. 收到 owner 导出的 Markdown 修改清单 → 按条目局部补丁，逐条回「已改 / 保留 + 理由」。

## 打包为聊天内嵌单文件

```powershell
node docs/design/tools/bundle-inline.mjs docs/design/<page>.html <output.html>
```

- 输出路径用聊天 scratch 目录或新文件名，不覆盖定稿；先打包再检查体积与控制台输出。
- 打包器逐项校验，**全部 PASS 才写出**：
  - 单文件 `< 512 KB`
  - 零 `100vh`
  - 零 `http://` / `https://`（离线单文件）
  - 零 `<img`
  - 零 `box-shadow` / `drop-shadow`
  - 零 `:root` 覆盖宿主命名变量（`--background/--foreground/--card/--border/--accent/--primary/--muted`）
  - 内联脚本通过 `vm.Script` 语法检查
- 因此物品图/角色图在预览稿中一律用内联 SVG 或 CSS 图位（禁 `<img>`、禁 data URL 外链）；任何 `FAIL` 都必须改源文件后重打包，不得绕过校验。

## 归档到 `docs/design/`

- 仅收录定稿与历史版本；新定稿命名沿用现有约定（如 `<page>-uiux-review-v3.html`、`<page>-uiux-plan-b-v5.html`、`home-daily-note-v1.html`）。
- 新版本进顶层；被替代的旧版本移入 `docs/design/archive/`，保留原字节不手改历史稿。
- 同步更新 `docs/design/README.md`：最新定稿表加一行（模块 / 预览稿相对链接 / 采用方案 / 关键定稿规则摘要 / 对应 Issue）并在「历史归档」表登记旧版。
- 同步检查相对链接无断链；归档改动通常由 opencode 开发 worker 提交，确认 `git diff --stat` 只含预期文件（若当前分支尚无 `docs/design/` 归档文件，先与 owner / 设计侧确认归档分支与提交策略）。

## 交付前自检清单

- [ ] 浅色 / 深色两套主题各看一遍：文本对比度、发丝边、状态色、图表/图位在双主题都成立。
- [ ] 切换「适配宽度 / 100% 原始像素」各看一遍：1920×1280 舞台无横向溢出、无截断、无重叠、列表/网格列宽均衡。
- [ ] 同屏唯一实心主按钮；展开态/编辑态/空态下顶栏按钮已降级。
- [ ] 所有游戏物品有对应图位；元素筛选用七元素图标；无 `<img>`/外链/emoji 伪图标。
- [ ] 「审阅批注」默认收起，开启后点选、批注、改文案、轻调参、导出 Markdown 正常，关闭后无残影。
- [ ] Copy gate 四问全过（复读标题？解释操作？泄露实现？教程空态？）。
- [ ] 打包校验全 PASS 且体积在限额内；单文件副本路径已准备。
- [ ] 若改了 `shared/`：回归 `sample-home.html`（双主题 + 缩放 + 审阅工具），顶层已有定稿文件未被改动。

## 常见坑

| 坑 | 正确做法 |
| --- | --- |
| 另写一套 CSS/JS 外壳或直接复制 150 KB 单文件改 | 新页面/大改版一律基于 `docs/design/shared/`；小微调才局部补丁 |
| 页面写死 `width:1920px` 或 `100vh`，宿主里溢出/留白 | 交给 `gg-shell.js` 舞台等比缩放；页面宽度用 100% 自适应 |
| 候选/列表按钮被拉成整行 | 结果卡用 grid `auto-fill minmax` 或限宽；按钮/输入框不铺满整行 |
| 预览稿里用了 `<img src="...">` / 在线图片 CDN / 投影 | 内联 SVG 或 CSS 图位；纯平零投影；遵守打包器全部红线 |
| 写一堆「点击后可…」「已保存到本地缓存」 | Copy gate 删除；只留高风险确认说明、可操作错误原因与真实元数据 |
| 在稿里堆彩色胶囊/图标圆壳/卡片套卡片 | 减法：每屏一个焦点，语义色只给真实状态 |
