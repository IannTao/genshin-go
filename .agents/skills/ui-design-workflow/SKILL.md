---
name: ui-design-workflow
description: >-
  Genshin-Go Windows 桌面工作台的 UI 设计方向与视觉评审工作流：新页面或改版前先用六行方向卡定方向，
  按需做 1920×1280 双主题高保真 HTML 方向对比页，实现后用真实渲染截图做三秒测试、减法与视觉审计，并回归静态/契约/全量门禁；
  用于把「高级/精致/太挤/像模板」落成可见改动，或只读评审现有界面。它不定义色板、字号或规范数值，
  规范与验收清单仍以 DESIGN.md 和 nsh-design-guides 为准；不用于纯业务逻辑、无界面变化的整理或已点名改法的日常小修。
metadata:
  research_source: oil-oil/oil-ui @ 456e6cf29db8a19c5d709aaedd8f11e5b03448c0 (MIT, research only; rules rewritten for Genshin-Go/NSH, no third-party files copied)
  companions: DESIGN.md, nsh-design-guides, nsh, ui/design, genshin-go-ui-rules, uiux-html-preview
---

# UI Design Workflow（方向 → 对比 → 实现 → 真实截图审计）

本 skill 只回答四件事：该不该探索方向、方向怎么写、实现后怎样用真实渲染截图审计、怎样收口门禁与报告。它**不新增视觉语言、令牌数值或验收规范**——规范与验收清单归 [DESIGN.md](../../../DESIGN.md) 与 [nsh-design-guides](../nsh-design-guides/SKILL.md)，本 skill 只提供可执行流程、防 AI 模板感清单与评审协议。逐条参考来源与取舍见 [references/oil-ui-adoption.md](references/oil-ui-adoption.md)。

## 权威与分工

| 来源 | 负责什么 | 本 skill 如何服从 |
| --- | --- | --- |
| [DESIGN.md](../../../DESIGN.md) + [ui/design/tokens.ts](../../../ui/design/tokens.ts) + [ui/design/components.tsx](../../../ui/design/components.tsx) | 双主题语义令牌、7 档桌面字号、`4px` 网格、`<= 6px` 圆角、纯平 `1px` 发丝边、UX 五态与组件边界 | 只从 `ui/design/{tokens.ts, spacing.ts, typography.ts, components.tsx, icons.ts}` 组合，不发明新数值 |
| [GLOSSARY.md](../../../GLOSSARY.md) | 规范中文玩家用语与排除词 | 方向卡文案、空态/错误与评审发现都引用规范名称 |
| [nsh-design-guides](../nsh-design-guides/SKILL.md) | 唯一 UI 规范、[motion-gate.md](../nsh-design-guides/references/motion-gate.md) 动效频率闸门、Accessibility / Finishing / Design review 清单 | 清单逐组收口；动效只按频率闸门裁剪，不按本 skill 加戏 |
| [nsh](../nsh/SKILL.md) | TSX 界面、原生桥接与 NSH CLI 写法 | 实现与测试查它 |
| [genshin-go-ui-rules](../genshin-go-ui-rules/SKILL.md) + [uiux-html-preview](../uiux-html-preview/SKILL.md) | 全站硬规则速查、高保真 HTML 预览稿与方向对比页流程、`docs/design/shared/` 公共底座、`docs/design/tools/bundle-inline.mjs` 打包与 `docs/design/` 归档 | 设计阶段高保真稿与方向对比页按此流程执行；不覆盖以上规范，发现冲突时显式上报 |
| 本 skill | 设计方向探索、按需并排对比、真实截图视觉审计、独立评审交接与防 AI 模板感检查 | 冲突时不得覆盖以上任何来源；发现规范文档与实现不一致时按优先级执行并显式上报 |

## 何时使用（任务分流）

| 任务 | 怎么走 |
| --- | --- |
| 已点名改法的小修：改文案、调一个数量、删指定元素、复用现有样式，或“保存按钮换文案” | 不做方向探索、不派评审；按 DESIGN.md / GLOSSARY 直接改。改了颜色、间距或版式的，仍要跑相关门禁并看目标页真实截图 |
| 只说过“不好看 / 太挤 / 再精致点 / 像模板”，没点名改哪里 | 不走小修路径：先按“六行方向卡”写明症状对应的可见决定，再进入对应流程 |
| 新页面、整页改版、明显重构主任务路径 | 写方向卡 → 默认自主选 1 个方向（或按用户已确认方向）→ 按 `uiux-html-preview` 出 1920×1280 浅/深双主题高保真 HTML 预览稿并归档 `docs/design/` → 实现 → 真实截图审计 → 有隔离子 Agent 时派一轮独立评审 |
| 用户明确要求比较方向或版式 | 在方向卡基础上叠加“并排方向对比”，需要画面时按 `uiux-html-preview` 做高保真 HTML 方向对比页并归档 `docs/design/`；用户从文字选定则不做对比画面 |
| 存量页加功能或局部优化 | 不重新决定品牌与色板；先读相邻页面与共享原语，保留既有骨架，从 `ui/design/` 源头修偏差，留基线截图对比 |
| 只读评审现有界面 | 只交付证据、诊断与建议，不改代码、不生成新方向、不进入修正循环 |
| 发现几份设计文档打架或文档与代码对不上 | 列出冲突交给用户裁决，不擅自合并改写；本仓库按 DESIGN.md 的权威顺序先落地并说明 |
| 纯业务逻辑、无界面变化的整理、营销官网/移动端/Web 前端 | 不使用本 skill；转对应工程流程或 `nsh-design-guides` 的既有范围 |

## 1. 方向卡：动手前写六行

新页面或整页改版，先在回复/任务的 `--note` 里写六行，不另起文档；每行都要是具体选择，写不出具体选择的行就是还没想清楚。用户说“你定 / 直接做”或无人值守时写完接着做；需要确认时把 2–5 行压成三四行发一次，全程只确认这一次。

1. **用户与任务**：谁、在 Windows 桌面工作台里来做什么、主视口是默认宽屏 `1920×1280`（最小窗口尺寸仍为 `760×600`），首屏按宽屏桌面布局展开。
2. **主角与主动作**：首屏和每个关键状态各一个主角、一个主动作（同一视口/同一决策组最多 1 个主按钮）；其余动作写明怎样降级，并写一条 `主动作 → 对象变化 → 状态反馈`。
3. **基线与偏离**：`Operate` 桌面工具基线是左侧导航 + 顶栏 + 唯一页头 + 紧凑筛选/操作行，首屏直接给第一排内容或工作区；写明本页哪一处不照做及来自本产品的理由，说不出理由就不偏离。不放首屏口号或解释页面的空泛段落。
4. **方向**：一句话北极星（第一眼感受 + 整页围绕什么展开）。禁止用“高级 / 精致 / 简洁 / 克制”当理由，先翻译成可观察决定：

   | 模糊词 | 翻译成可观察决定 |
   | --- | --- |
   | 高级 | 哪一层级靠字号/明度/留白拉开，色相与强调色最多几个角色 |
   | 精致 | 对齐到哪几条 4px 网格脊线，圆角只用 2/4/6，发丝边归属谁，图标尺寸统一到哪一档 |
   | 简洁 | 密度档位 + 删掉哪些解释、重复状态或卡片层，保留哪些任务必需信息 |
   | 克制 | 强调色/语义色占比上限，动效幅度与频率闸门结论 |

5. **字体、色彩、主视觉**：不选新字族或新色板——固定使用 [ui/design/typography.ts](../../../ui/design/typography.ts) 的 7 档字号与系统无衬线回退、[ui/design/tokens.ts](../../../ui/design/tokens.ts) 的双主题语义令牌、[ui/design/icons.ts](../../../ui/design/icons.ts) 的 Lucide `stroke-width=2` 图标；主视觉来自真实产品内容或数据卡片，不用生图插画、emoji、字符或彩色装饰图标壳。需要新语义角色时先在 `ui/design/` 加令牌/原语并补对应 TSX 测试或视觉证据，同步 DESIGN.md，再回页面用。
6. **动效与状态**：在 DESIGN.md §07 / [motion-gate.md](../nsh-design-guides/references/motion-gate.md) 的 Motion Inventory 登记本次交互并通过频率闸门（键盘、100+/天、功能数据 `0ms`；中频微反馈 `<= 160ms`；偶发浮层 `150–250ms`、退场快于进场、`ease-out`、`reduce_motion()`）；同时列清五态（空 / 加载 / 正常 / 部分成功降级 / 错误）与适用的桌面专项态（首次未配置、需管理员、只读、数据过期）。

**方向对比不是换品牌主题**：工作台的方向只在**页面骨架、信息分组与层级、密度、主操作路径、渐进披露与文案结构**上拉开；色板、字号、图标库、双主题和平面发丝边对所有候选固定不变。落地页那套“每个方向换字体/色相家族/材质引擎/生图主视觉”的做法不适用于本项目。

## 2. 并排方向对比（仅明确要求或方向确实未定且成本高时）

- **先用文字收敛**：每个候选三四行写感觉、首屏、核心动作、骨架与取舍，附推荐及理由，再问用户选哪个；用户从文字能选定，就只做一个，不制作对比画面。
- **用户要看实际画面时**：默认最多 3 个候选（数量服从用户），共用同一份真实示例数据（优先复用 `crates/workbench/examples/seed_ui_fixture.rs` 的隔离夹具）与同一批产品事实；任意两个候选在 `{首屏骨架/内容分组/主操作路径/密度}` 四项里至少两项不同，禁止只换配色/圆角/装饰凑数。
- **载体**：按 [genshin-go-ui-rules](../genshin-go-ui-rules/SKILL.md) 与 [uiux-html-preview](../uiux-html-preview/SKILL.md) 的新流程，基于仓库内 `docs/design/shared/` 公共底座制作 `1920×1280` 浅/深双主题高保真可交互 HTML 方向对比页（一份可切换 A/B/C 的对比页，或按确认方向做单方向高保真预览稿），用 `docs/design/tools/bundle-inline.mjs` 打包单文件供聊天内嵌审阅；定稿归档到 `docs/design/`（顶层定稿 + `archive/` 旧版 + `docs/design/README.md` 索引），历史定稿保留原字节不手改。过程稿与打包副本只放已忽略的 `.scratch/ui-review/<task>/` 或仓库外临时目录，不把过程文件带进正式提交。
- **核对**：方向对比页与高保真预览稿按 `uiux-html-preview` 固定 `1920×1280` 画布，浅/深双主题与「适配宽度 / 100% 原始像素」各看一遍，缩到约 `480px` 宽并排看，再遮住标题/说明盲看——若看不出方向差异或明暗块面分布雷同，回到骨架重做。选定后记录选择与理由作为后续评审基线，结束时清理临时文件；实装阶段仍用 `./scripts/capture-ui.ps1 -Seeded` 导出 `1920×1280` 浅/深真实截图做视觉审计。

## 3. 实现：用共享原语，靠结构而不是装饰

动手前读最近页面的实现与 `ui/design/` 原语；缺变体先扩 `ui/design/` 并补测试，不在业务页拼样式。以下为高频检查点（完整规则见 [DESIGN.md](../../../DESIGN.md) §05/§06/§08 与 [nsh-design-guides](../nsh-design-guides/SKILL.md)）：

- **页面骨架**：TSX 一级页用带 `launcher-page-shell` 的居中滚动容器与三档 `CONTENT_*_MAX_WIDTH`（`CONTENT_NARROW_MAX_WIDTH = 1120` / `CONTENT_MAX_WIDTH = 1440` / `CONTENT_WIDE_MAX_WIDTH = 1600`，默认 `1920×1280` 宽屏下居中限宽、不整行拉伸也不两侧大片留白）；独立动作放 `ActionRow`，绝不让按钮或输入框铺满整行；输入按语义限宽。
- **主次与选择**：主操作复用 `ui/design/components.tsx` 的 `Button variant="primary"`，危险确认复用 `ConfirmDialog` 的 `destructive` 与 `variant="danger"`；次按钮不手写颜色覆盖；选中只用 `navActiveBg` + `navActiveInk` 表面并声明 `selected`，禁止前缘竖条或单侧边框。
- **信息密度**：历史明细、近 7 日/月历记录、大量校验项默认收进 `DisclosureSection`（默认收起）；列表行遵守标题 → 正文 → 元信息三层；数字/时间/UID/统计使用 `fontVariant: ["tabular-nums"]`；空闲无事不渲染「暂无…」横幅，不写复读副标题或第二条状态行。
- **弹性与 DPI**：TSX 弹性容器内文本或子容器补 `flex: 1, minWidth: 0` 或 `flexWrap: "wrap"`；长路径/长名称给完整内容入口；兼容 Windows `100% / 125% / 150%` 文本缩放，不写死截断中文的窄宽度。
- **令牌与对比度**：只用 `ui/design/tokens.ts` 的 `p()` 语义令牌，不硬编码十六进制/`rgb()`/`hsl()` 颜色，不用颜色作为唯一状态提示；纯平 `1px` 发丝边分层、不用投影、容器圆角 `<= 6px`；纯图标按钮复用 `IconButton` 并带 `label` + `tooltip`，所有可点击元素使用 `Button` / `IconButton` / `nsh/base` 语义控件。
- **动效**：先过频率闸门再写；按压微反馈 `scale(0.97)`（图标 `0.95`）`100–160ms`，浮层从 `scale(0.95) + opacity: 0` 起步、禁 `scale(0)`、禁 `ease-in`，退场快于进场，全部守卫 `reduce_motion()`；高频导航/页签/筛选/键盘路径保持 `0ms`。

**本项目真实治理案例（改前先对照防复发）**：

- `#187` 十页四态视觉验收（[docs/validation/issue-179.md](../../../docs/validation/issue-179.md)）当场发现 F1 成就未选 UID 空态缺唯一主 CTA、F2 米游社未授权主任务用了次按钮、F3 已拥有角色创建 UID 用了次按钮；这类“主任务不够重 / 空态没下一步”只能靠真实截图审计发现。
- `#176`（`e1964f9`）清零 P0 并加固门禁；`#178/#181–#186/#199` 收敛排版原语、等宽数字、伪图标、窄窗溢出、共享分页/弹窗；2026-12-17 UI/UX 治理（`c7d122f`）集中修复宽窗整行拉伸（新增 `max_w`、`HERO_MAX_HEIGHT` 与有限宽输入）、折叠区、三层列表、空闲 `Notice::info` 等共性缺陷。
- `scripts/check-static.ps1` 现为零豁免门禁：TSX 颜色/字号/间距/圆角/伪图标/高危 `Dialog` 绕过与文档断链均直接失败；`scripts/capture-ui.ps1 -Seeded` 覆盖默认 `1920×1280` 宽屏 `light/dark` 双主题两视图（20 张全页截图）。不要为过门禁造新豁免。

## 4. 真实截图与视觉审计

仅跑无头单测或 `App.test.tsx` 不能证明视觉排版正确（[DESIGN.md](../../../DESIGN.md) §08 明示）；必须实际渲染并**打开图片逐张看**。截图脚本自带隔离临时数据目录与离线夹具，输出默认在已忽略的 `.scratch/ui-review/<page>/`，证据不提交。

```powershell
./scripts/check-static.ps1
nsh check
nsh test
./scripts/capture-ui.ps1 -Seeded -Page <page>   # 有数据双主题宽屏；-Page all 跑全部页面；检查空态时去掉 -Seeded
```

`capture-ui.ps1 -Seeded` 输出 `<page>-light.png` 与 `<page>-dark.png`（默认 `1920×1280` 宽屏视口、浅/深双主题；脚本会校验截图比例、纯黑帧、页面限宽/居中与浅/深主题亮度关系）。涉及侧栏收起、错误/降级或交互后状态时，现有截图不够就另行取证（优先已有测试/隔离夹具；需要真实窗口只走 `./scripts/dev-launch.ps1` 的隔离启动，禁止启动真实游戏或写真实数据目录）。

逐张执行以下审计并写进交付记录：

1. **三秒测试 + 缩略图**：把宽窗截图缩到约 `480px` 宽看三秒，再遮住页面标题看一次，写下“它像哪一类桌面工具、第一眼看到什么”。应能说清本页主角、当前状态与唯一主动作；若像通用组件库默认拼装、主视觉占位或找不到主任务，记为阻断问题。工具/后台沿用侧栏、紧凑工具条、数据表这类高效品类基线不扣分，但要看表面层次是否干净透气、核心业务关系与异常焦点是否一眼可辨。
2. **去色层级**：暂时忽略绿色强调与语义色，标题 / 正文 / 元信息仍应靠 `INK` / `BODY_INK` / `MUTED_INK` 与字号字重分层，且全页只有一个最重的主操作；若去掉颜色就没主次，先修层级不要加彩色。
3. **逐组核对规范**：按 [DESIGN.md](../../../DESIGN.md) §02–§08 与 [nsh-design-guides](../nsh-design-guides/SKILL.md) 的 `Accessibility checklist`、`Finishing checklist`、`Design review checklist` 逐组检查——双主题、7 档字号、无负字距、等宽数字、3 层列表、4px 网格、`<= 6px` 圆角、无竖条选中、限宽输入/按钮不拉伸、`1920×1280` 宽屏居中限宽与三档宽度铺展、最小窗口约束下零横向溢出/截断/重叠、展开/收起侧栏、五态完整、键盘焦点与图标按钮名称、GLOSSARY 文案与技术词零泄露、动效频率闸门与 `reduce_motion()`。任何一组的失败都阻断交付。
4. **减法与 AI 味清查**：每屏只留一个焦点；逐条删掉填缝小字、重复指标/副标题/状态条、空闲提示、卡片套卡片与无信息增量的装饰。重点核查四类高频模板感（源自 oil-ui `shoot.mjs` 机械 lint 的人工版）：同屏 `>= 3` 块各自加框/投影或 `>= 4` 张灰底填充白卡（本仓还明令禁投影）；同屏/同列表重复同色状态或告警胶囊；正文/列表字重 `>= 600` 泛滥或大号指标数字全员加粗；`>= 3` 个装饰性彩底小图标圆壳。报出来先删/降权，确属业务必需才保留并在交付说明写明理由。
5. **说出口的结果要核实**：按钮与状态声称“已保存 / 已导入 / 已导出 / 已移除”时，用现有交互测试或隔离启动核对原值重新打开仍在、失败原地标出且保留输入、重试不重复；做不到就明写未验证，不拿静态截图冒充交互通过。

## 5. 独立视觉评审协议（有隔离且能看图的子 Agent 时）

- **何时派**：新页面、整页改版或选定方向完成代表性页面后派一轮（单页也派）；存量页只做润色时按 DESIGN.md 对齐规范、不打分；小修不派。先自查截图并确认静态门禁通过，再交接。
- **交接物料**：当前版本截图（受影响页面 `1920×1280` 浅/深双主题两张，或按需补充其他状态证据，注明视口/主题）、用户原始任务与约束（Windows 桌面工作台、既有纸白终端双主题、不换色板/字族/图标库）、选定方向的一句话；需要时附 DESIGN.md 摘录或相邻页面基线截图。**不给**源代码、为自己做法辩护的说明、之前评审的分数；证据须是当前版本，未改动状态可沿用并注明。
- **评审者职责**：只读，不改文件、不生成新方向、不启动其他评审者、不猜不存在的文件/行号。读 [DESIGN.md](../../../DESIGN.md)、[GLOSSARY.md](../../../GLOSSARY.md) 与 [nsh-design-guides](../nsh-design-guides/SKILL.md) 后，按影响从大到小输出简洁结构化清单：
  - 每条写成 `[阻断/改进 N] 位置：现象 → 修完可验收的结果`；阻断项只收违反规范/清单、挡任务、读不清、缺状态或明显默认模板做法者，先列阻断再列改进，各最多 5 条（优先 Top 3–5）。
  - 若首屏骨架仍是通用模板或主任务三秒说不清，第一条写“重做”，点名区块与原因，不在被否定的骨架上列修补建议。
  - 倒数第二行写“保留：……”，点名一两处修改时不能磨平的辨识度或有效选择。
  - 末尾给出明确结论：对 Accessibility / Finishing / Design review 三组清单逐组“通过 / 需修”，未看到或无法验证的内容写“未验证”，只有静态截图不得声称交互或动效已通过。
- **主 Agent 处理**：按影响顺序改；第一条是“重做”就回到方向卡/骨架重选，不逐条修补；把“太挤 / 层级不清”落成具体的间距、字号字重、令牌或原语调整；保留项记进交付说明，改时别修平；与用户锁定的品牌或 DESIGN.md 冲突的建议，写明一句理由后不采纳；审美僵持且无可见收益时保留最佳版本并停止循环。无隔离子 Agent 或不能看图时，对着截图按本协议自查，并在交付里写“未独立评审”；没有实际画面时写“未验证实际视觉”，不打分。

## 6. 门禁回归与交付报告

每次界面改动的收口顺序（命令语义见 [AGENTS.md](../../../AGENTS.md)）：

1. `./scripts/check-static.ps1` —— 零豁免 UI 门禁与文档断链检查。
2. `nsh check` 与 `cargo test --locked --lib` —— Rust 与 TSX 类型检查、桥接契约和领域单测（宽窄/最大化视口、双主题、键盘安全默认、玩家文案与 `testId` 稳定性）。
3. `./scripts/capture-ui.ps1 -Seeded -Page <page>` 并实际看完全部浅/深双主题宽屏截图（必要时补空态/错误/侧栏收起证据）。
4. 开发中快检 `./scripts/check-windows.ps1 -Fast`；合并前本地跑一次全量 `./scripts/check-windows.ps1`（全量串行：不要与其他 worker 并发跑完整全量，先看 `./scripts/target-usage.ps1` 并确认窗口；CI 同样运行该脚本）。
5. 按 [nsh-design-guides](../nsh-design-guides/SKILL.md) 的 `Accessibility checklist`、`Finishing checklist`、`Design review checklist` 与 `motion-gate` 逐组汇报“通过 / 已修 / 未验证”，不只写“测试过了”。

**交付说明五件事**：① 选定的方向和理由（或小修为何不走方向流程）；② 改了什么、哪些没做及原因；③ 动效结论（Motion Inventory 闸门或“无新增动效”）；④ 评审结果与主要问题如何处理，没派时写“未独立评审”；⑤ 证据与验证位置（截图目录、测试/门禁命令与结果；注明静态截图与交互验证各自覆盖了什么）。只报告实际跑过和实际看过的结果。

## 常见坑

| 坑 | 为什么错 / 本项目案例 | 正确做法 |
| --- | --- | --- |
| 只跑单测或 `LayoutHarness` 就交付 | 布局契约不证明视觉层级、对比与对齐正确（DESIGN.md §08；`#187` 的三处主 CTA 问题就是截图发现的） | 必须跑 `capture-ui.ps1 -Seeded` 并打开图逐张看 |
| 只看单视口/单主题或忽略宽屏布局 | 默认 `1920×1280` 宽屏下三档限宽与网格列数失衡会出现明显偏窄、孤行或过度拉伸；最小窗口仍要守住 `760×600` 防溢出写法 | 双主题宽屏截图全覆盖 + `max_w` / 限宽档位 + `action_row()` + 限宽输入 + `.min_w(px(0.0))` / `.flex_wrap()` |
| 主任务/空态用次按钮或没有下一步 | `#187` F1–F3：成就空态无 CTA、社区未授权与已拥有角色创建 UID 主任务不突出 | 空态给唯一主引导 CTA，同一决策组只留一个 `primary_button*` |
| 用装饰补“高级感”：胶囊眉标、彩色圆底图标、卡片套卡片、重复状态胶囊、正文粗体泛滥 | 模板感来源；纸白终端 + 纯平发丝边容不下装饰堆叠 | 减法与去重复；每屏一个焦点，语义色只给真实状态 |
| 选中态用前缘竖条/单侧边框，或 ACCENT 实心+白字 | 破坏圆角轮廓且与主操作抢权重（DESIGN.md §04） | 只用 `NAV_ACTIVE_BG` + `NAV_ACTIVE_INK` 表面并声明 `selected` |
| 硬编码颜色、`rgb()`/`hsl()`、7 档外字号、4px 外间距、超过 6px 圆角 | 静态门禁零豁免直接失败，双主题与对比度易失控 | 只消费 `ui/design/` 令牌与共享原语；缺角色先扩 `ui/design/` 并补测试与 DESIGN.md |
| 空闲时渲染 `Notice::info("暂无…")`、复读副标题、同页第二条状态行 | 占位噪音，`check-static.ps1` 已拦截“暂无…”横幅 | 空闲返回 `None`；信息只出现一次，状态条唯一 |
| 把 oil-ui 的 Web 工具/风格私货整包搬进来：生图主视觉、多字族多色板、滚动叙事、弹簧/布局过渡、`shoot.mjs`/`motion_check.mjs` 脚本或第三方风格库 | 本项目是 Rust + NSH 自绘 Windows 桌面工具，不是营销落地页，且不引入外部 skill 脚本 | 只借流程理念：方向卡、对比、三秒测试、减法、只读评审；设计阶段高保真稿/方向对比页用 `docs/design/shared/` 公共底座 + `uiux-html-preview` + `bundle-inline.mjs` 并归档 `docs/design/`，实装截图与门禁仍用 `capture-ui.ps1` + 既有门禁；不整包复制第三方内容 |
| 文案出现内部技术词、客套话、emoji 字符图标、中文负字距、数字缺 `.tabular_nums()` | `FORBIDDEN_PLAYER_JARGON`、GLOSSARY 与排版规则会判失败；玩家看不懂 | 用规范玩家名称与动作化按钮；图标只用 `icon_svg`；数字链式 `.tabular_nums()` |
| 评审只给源码/自辩或凭截图猜交互，没看图却报“已通过” | 失去独立性或伪造证据；静态图不能证明动效/流程 | 交接只给截图、任务与约束；没派/没看就写“未独立评审”或“未验证实际视觉”；交互另用测试/隔离启动核实 |
| 启动真实游戏、写真实数据目录或改主检出 | 污染真实用户数据；按 AGENTS.md 只能隔离运行 | 截图/测试用脚本自带临时目录与离线夹具，人工运行只走 `./scripts/dev-launch.ps1`，不留临时文件 |

## 参考资料

- [references/oil-ui-adoption.md](references/oil-ui-adoption.md) —— 参考项目 `oil-oil/oil-ui` 的逐条采纳 / 改写 / 舍弃结论、来源 commit 与 MIT 许可说明（仅研究借鉴，未复制其文件或脚本）。
- [genshin-go-ui-rules](../genshin-go-ui-rules/SKILL.md)、[uiux-html-preview](../uiux-html-preview/SKILL.md)、[docs/design/README.md](../../../docs/design/README.md) —— 全站 UI/UX 硬规则、高保真 HTML 预览稿/方向对比页公共底座与归档真源。
- [DESIGN.md](../../../DESIGN.md)、[ui/design/tokens.ts](../../../ui/design/tokens.ts)、[ui/design/components.tsx](../../../ui/design/components.tsx)、[nsh-design-guides](../nsh-design-guides/SKILL.md)、[nsh](../nsh/SKILL.md)。
- [docs/validation/issue-179.md](../../../docs/validation/issue-179.md) 与 `#176` / `c7d122f` 提交记录 —— 本次 UI/UX 治理真实案例来源。
