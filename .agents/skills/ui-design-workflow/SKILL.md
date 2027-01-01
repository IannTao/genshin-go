---
name: ui-design-workflow
description: >-
  Genshin-Go Windows 桌面工作台单一 UI 设计流程入口：页面只读诊断与方向探索、1920×1280 双主题高保真 HTML 预览稿、
  定稿交接、实装 1920×1280 真实截图审计与复核。规范、令牌与验收清单按 DESIGN.md 权威顺序执行；
  本 skill 只提供流程、交付模板与评审协议，不定义色板、字号或数值。用于新页面、整页改版、UI/UX 评审、
  设计稿对齐、定稿交接与实装验收请求。
metadata:
  research_source: oil-oil/oil-ui @ 456e6cf29db8a19c5d709aaedd8f11e5b03448c0 (MIT, research only; rules rewritten for Genshin-Go/NSH, no third-party files copied)
  companions: DESIGN.md, nsh-design-guides, nsh, genshin-go-ui-rules
  references: references/html-preview.md, references/handoff-acceptance.md, references/oil-ui-adoption.md
---

# UI Design Workflow（诊断 → 方向 → 预览 → 交接 → 真机截图审计与验收）

本 skill 是 Genshin-Go 唯一的 UI 设计流程入口，负责可执行流程、防 AI 模板感清单与评审/交接协议；**不新增视觉语言、令牌数值或验收规范**。规范与验收按 [DESIGN.md](../../../DESIGN.md)「权威来源与冲突仲裁」定义执行：

- 规范、主题令牌与组件边界：[DESIGN.md](../../../DESIGN.md)、[ui/design/tokens.ts](../../../ui/design/tokens.ts)、[GLOSSARY.md](../../../GLOSSARY.md)；
- UI 规范、动效频率闸门与验收清单：[nsh-design-guides](../nsh-design-guides/SKILL.md) 与 [motion-gate.md](../nsh-design-guides/references/motion-gate.md)；
- owner 拍板记录：[genshin-go-ui-rules](../genshin-go-ui-rules/SKILL.md)；
- NSH `0.12.0` TSX/原生桥接写法与接口：[nsh](../nsh/SKILL.md)；
- 流程参考：[references/html-preview.md](references/html-preview.md)（高保真预览稿/公共底座/打包/归档）、[references/handoff-acceptance.md](references/handoff-acceptance.md)（定稿交接与实装截图验收）、[references/oil-ui-adoption.md](references/oil-ui-adoption.md)（规则逐条取舍与 MIT 来源）。

发现规范冲突或文档与代码不一致时，按 [DESIGN.md](../../../DESIGN.md) 权威顺序先落地，同时列出冲突与证据交 owner 裁决，不擅自合并改写。

## 何时使用（任务分流）

| 任务 | 怎么走 |
| --- | --- |
| 已点名改法的小修：改文案、调一个数量、删指定元素、复用现有样式 | 不做方向探索、不派评审；按 [DESIGN.md](../../../DESIGN.md) / [GLOSSARY.md](../../../GLOSSARY.md) 直接改。改了颜色、间距或版式的，仍跑门禁并看目标页真实截图 |
| 只说过“不好看 / 太挤 / 再精致点 / 像模板”，没点名改哪里 | 先做阶段 1 只读诊断与六行方向卡，再按范围进入预览/实现/审计 |
| 新页面、整页改版、明显重构主任务路径、owner 说「逐条优化」 | 阶段 1 诊断 + 方向卡 → 阶段 2 高保真稿（v1→vN，归档 `docs/design/`）→ 交付实现 → 阶段 3 真机截图审计 → 有隔离子 Agent 时阶段 5 派一轮独立评审 |
| 用户明确要求比较方向或版式 | 方向卡后叠加并排方向对比：用户能从文字选定则不做对比画面；需要画面时按阶段 2 做 2–3 套同令牌可交互对比页 |
| 已定方向后的精修（v2/v3…）或按 owner 批注改稿 | 按 [references/html-preview.md](references/html-preview.md) 局部/版本化改稿，把新版本与改动点回给 owner |
| 小微调：改文案、调一个数量/间距、删指定元素、复用现有样式，或审阅导出的 Markdown 清单 | 走 [references/html-preview.md](references/html-preview.md)「小微调局部补丁」：只改目标位置，不重跑全量摸底、不重写整份单文件；涉及实装则走验收 |
| 「Genshin-Go开发负责人」发来分支阶段验收 / 复核请求 | 按阶段 4 与 [references/handoff-acceptance.md](references/handoff-acceptance.md)「实装截图验收」逐张看图，回「通过放行」或「阻塞缺陷清单」 |
| 定稿后要求设计文档归档 / 索引同步 | 按 [references/html-preview.md](references/html-preview.md)「归档到 docs/design」 |
| 存量页加功能或局部优化 | 不重新决定品牌与色板；先读相邻页面与共享原语，保留既有骨架，从 `ui/design/` 源头修偏差，留基线截图对比 |
| 只读评审现有界面 | 只交付证据、诊断与建议，不改代码、不生成新方向、不进入修正循环 |
| 纯业务逻辑、无界面变化的整理、营销官网/移动端/Web 前端 | 不使用本 skill；转对应工程流程或 [nsh-design-guides](../nsh-design-guides/SKILL.md) 的既有范围 |

## 共通纪律

- **先对齐再实现**：功能落地前先用可交互 HTML 高保真预览稿对齐页面骨架、信息层级、主次操作与交互流；必要时先出 2–3 套方向对比页。owner 拍板后再交接开发。
- **设计阶段不直接改业务代码**：本角色只做只读诊断、设计稿、批注整理与视觉验收；实现交给「Genshin-Go开发负责人」协调开发完成。
- **模型分工（团队约定）**：仅 UI/UX 设计阶段（页面诊断、高保真 HTML 预览、视觉评审）派出的 worker 用 agy-helium（`--agent antigravity --model gemini-4-helium`）；开票、开发实现等非设计阶段交 opencode。
- **只读红线**：诊断与设计阶段仓库 `git status --porcelain` 必须为空（`docs/design/` 定稿归档除外，且需 owner 同意/明确要求）；产物只放聊天 scratch、仓库已忽略的 `.scratch/` 或仓库外临时目录；不启动真实游戏、不写真实数据目录。
- **证据纪律**：只汇报实际打开看过的截图与实际跑过的命令；没看就写「未验证 / 未独立评审」；静态截图不能冒充交互、持久化或动效已通过。
- **结论用语固定**：验收结论只有「**通过放行**」或「**阻塞缺陷清单（截图路径 + 偏差项）**」；可取舍与建议单列，不与阻断项混写。
- **产物落点**：
  - 定稿高保真稿 → 仓库 `docs/design/<name>.html`，索引 [docs/design/README.md](../../../docs/design/README.md)，历史版本 `docs/design/archive/`；
  - 聊天内嵌单文件副本 → 在仓库根目录运行 `node docs/design/tools/bundle-inline.mjs <input> <output>`，输出到聊天 scratch 或新文件名，不覆盖定稿；
  - 实装验收截图 → 仓库已忽略的临时目录 `.scratch/ui-verify/<issue>-<slug>/`（或仓库外临时目录），在回复里给完整路径。
- **待 owner 拍板事项**：关键取舍（方向选择、是否接受某降级/取舍、跨规范冲突）用待拍板项（如 Orca 的 Needs you 项）交 owner 拍板；不要把待拍板事项静默当成定论。

### 交付物骨架（每种阶段的固定产出）

1. **诊断/方向阶段**：逐条诊断（`XX-01` 编号）+ 数据能力边界结论 + 方向卡 +（按需）2–3 套方向对比页 HTML 路径 + 推荐顺序与理由。
2. **高保真预览阶段**：可交互 HTML 路径（或单文件聊天副本）+ 版本号 + 本版改了什么 + 审阅方式（开启「审阅批注」工具条批注/改文案/轻调参/导出 Markdown 清单）+ 未决取舍。
3. **定稿交接**：预览稿路径 + 采用方案/版本 + 必须实现的关键规则 + 允许取舍（ALIGNMENT-NOTES）+ 需截图的页面/状态/主题 + 对应 issue。
4. **实装验收/复核**：结论（通过放行 / 阻塞缺陷清单）+ 证据截图路径 + 取舍确认 + 非阻塞建议 + 收口检查清单结果 + 未验证边界。

## 阶段 1：只读诊断与方向探索

### 1.1 只读摸底：页面 + 数据能力边界

先读最近页面实现与规范，再下判断：

- 页面 TSX（`ui/<page>/`）、桥接投影（`crates/workbench/src/*.rs` 对应 projection）、共享原语 `ui/design/{tokens.ts, spacing.ts, typography.ts, components.tsx, icons.ts}`。
- 规范：`DESIGN.md`、`GLOSSARY.md`、`nsh-design-guides`（含 motion-gate）、`docs/design/README.md` 中相邻页定稿规则与对应预览稿（均在仓库 `docs/design/` 内直接查阅）。
- 需要真实数据/示例数据时优先参考 `crates/workbench/examples/seed_ui_fixture.rs` 与现有测试夹具；不启动真实游戏、不写真实数据目录。
- **数据能力边界结论必须明确分三档**，防止设计出不存在的数据：
  1. 已有现成结构化字段（直接可用）；
  2. 仅能由前端/文案层表达（标注为 UI 标记，不声称是真实数据）；
  3. 需要新增 Rust 投影 / 桥接字段 / 单测（列为实现前置项）。
- 同步核查图片与图标能力：游戏物品图（角色立绘/头像、圣遗物部位图、武器图、天赋、命座、经验书、摩拉等）是否来自真实官方 ImageCache / `ProfileIcon` 数据源，字段是否已投影（案例：霜尘推荐表 `setKey` 未投影会退化成占位图）；元素筛选项是否有七元素图标。

### 1.2 逐条诊断（编号）

输出格式：`[严重度] XX-01 位置：现状现象 → 用户可感知的影响 / 偏差项 → 建议改法`。

- 编号用页面缩写（如 `AC-01`、`PL-03`、`GR-02`），便于 owner 与开发引用。
- 严重度分「阻断/改进」：阻断 = 挡任务、缺状态、缺主 CTA、违反硬规则、模板感重；改进 = 层级、密度、文案、动效细化。
- 重点维度：信息架构与首屏骨架、每屏唯一主角与唯一实心主按钮、主次操作降级、空/加载/错误/部分成功/只读等五态、密度与渐进披露、表格/列表行层级、文案 Copy gate（零解释性废话）、有图必显、双主题对比度、键盘焦点与安全弹窗。
- 不把源码风格问题混进 UI/UX 诊断。

### 1.3 六行方向卡（动手前必写）

新页面或整页改版，先在回复/任务的 `--note` 里写六行，不另起文档；每行都要是具体选择，写不出具体选择的行就是还没想清楚。用户说“你定 / 直接做”或无人值守时写完接着做；需要确认时把 2–5 行压成三四行发一次，全程只确认这一次。

方向只在**页面骨架、信息分组与层级、密度、主操作路径、渐进披露与文案结构**上拉开；色板、字号、图标库、双主题和纯平发丝边对所有候选固定不变。

1. **用户与任务**：谁、在 Windows 桌面工作台里来做什么、主视口是默认宽屏 `1920×1280`（最小窗口尺寸仍为 `760×600`），首屏按宽屏桌面布局展开。
2. **主角与主动作**：首屏和每个关键状态各一个主角、一个主动作（同一视口/同一决策组最多 1 个实心主按钮）；其余动作写明怎样降级，并写一条 `主动作 → 对象变化 → 状态反馈`。
3. **基线与偏离**：`Operate` 桌面工具基线是左侧导航 + 顶栏 + 唯一页头 + 紧凑筛选/操作行，首屏直接给第一排内容或工作区；写明本页哪一处不照做及来自本产品的理由，说不出理由就不偏离。不放首屏口号或解释页面的空泛段落。
4. **方向**：一句话北极星（第一眼感受 + 整页围绕什么展开）。禁止用“高级 / 精致 / 简洁 / 克制”当理由，先翻译成可观察决定：

   | 模糊词 | 翻译成可观察决定 |
   | --- | --- |
   | 高级 | 哪一层级靠字号/明度/留白拉开，色相与强调色最多几个角色 |
   | 精致 | 对齐到哪几条 4px 网格脊线，圆角只用 2/4/6，发丝边归属谁，图标尺寸统一到哪一档 |
   | 简洁 | 密度档位 + 删掉哪些解释、重复状态或卡片层，保留哪些任务必需信息 |
   | 克制 | 强调色/语义色占比上限，动效幅度与频率闸门结论 |

5. **字体、色彩、主视觉**：不选新字族或新色板——固定使用 [ui/design/typography.ts](../../../ui/design/typography.ts) 的字号常量、[ui/design/tokens.ts](../../../ui/design/tokens.ts) 的双主题语义令牌、[ui/design/icons.ts](../../../ui/design/icons.ts) 的 Lucide 图标；主视觉来自真实产品内容或数据卡片，不用生图插画、emoji、字符或彩色装饰图标壳。需要新语义角色时先在 `ui/design/` 加令牌/原语并补对应 TSX 测试或视觉证据，同步 DESIGN.md，再回页面用。
6. **动效与状态**：按 [DESIGN.md](../../../DESIGN.md) §07 / [motion-gate.md](../nsh-design-guides/references/motion-gate.md) 的 Motion Inventory 登记本次交互并通过频率闸门；同时列清五态（空 / 加载 / 正常 / 部分成功降级 / 错误）与适用的桌面专项态（首次未配置、需管理员、只读、数据过期）。

**方向对比不是换品牌主题**：工作台的方向只在**页面骨架、信息分组与层级、密度、主操作路径、渐进披露与文案结构**上拉开；色板、字号、图标库、双主题和平面发丝边对所有候选固定不变。落地页那套“每个方向换字体/色相家族/材质引擎/生图主视觉”的做法不适用于本项目。

### 1.4 并排方向对比（仅明确要求或方向确实未定且成本高时）

- **先用文字收敛**：每个候选三四行写感觉、首屏、核心动作、骨架与取舍，附推荐及理由，再问用户选哪个；用户从文字能选定，就只做一个，不制作对比画面。
- **用户要看实际画面时**：默认最多 3 个候选（数量服从用户），共用同一份真实示例数据（优先复用 `crates/workbench/examples/seed_ui_fixture.rs` 的隔离夹具）与同一批产品事实；任意两个候选在 `{首屏骨架/内容分组/主操作路径/密度}` 四项里至少两项不同，禁止只换配色/圆角/装饰凑数。
- **载体**：按 [references/html-preview.md](references/html-preview.md) 基于仓库内 `docs/design/shared/` 公共底座制作 `1920×1280` 浅/深双主题高保真可交互 HTML 方向对比页（一份可切换 A/B/C 的对比页，或按确认方向做单方向高保真预览稿），用 `docs/design/tools/bundle-inline.mjs` 打包单文件供聊天内嵌审阅；定稿归档到 `docs/design/`（顶层定稿 + `archive/` 旧版 + `docs/design/README.md` 索引），历史定稿保留原字节不手改。过程稿与打包副本只放已忽略的 `.scratch/ui-review/<task>/` 或仓库外临时目录，不把过程文件带进正式提交。
- **核对**：方向对比页与高保真预览稿固定 `1920×1280` 画布，浅/深双主题与「适配宽度 / 100% 原始像素」各看一遍，缩到约 `480px` 宽并排看，再遮住标题/说明盲看——若看不出方向差异或明暗块面分布雷同，回到骨架重做。选定后记录选择与理由作为后续评审基线，结束时清理临时文件。

### 1.5 owner 拍板、迭代与设计 worker

- 把关键取舍写清楚，必要时开待拍板项（如 Orca Needs you）让 owner 拍板（方向选择、数据能力降级、是否新增 Rust 投影、是否保留某字段/开关）。
- owner 选定后建/更新版本号：`<page>-uiux-review-v1.html` → 方案定稿后可按 `<page>-uiux-plan-b-v5.html` 演进，或直接精修至定稿；按 owner 批注逐条回应「已改 / 保留并说明 / 需确认」。
- 需要时派设计 worker（仅 UI/UX 设计阶段使用 Gemini Helium，团队约定，仅在具备多 agent 协作工具时适用）：
  `orca orchestration worker-start --worktree new-child --repo Genshin-Go --agent antigravity --model gemini-4-helium --spec '...'`
- spec 必含：任务目标与范围、只读边界（`git status` 为空、不启动真实游戏/不写真实数据）、产物输出目录（聊天 scratch、仓库已忽略的 `.scratch/` 或临时目录）与文件名、必须引用仓库内 `docs/design/shared/` 公共底座（或按「小微调局部补丁」说明）、真实示例数据与图片/图标规则、1920×1280 浅/深双主题与缩放切换、验收清单与回报格式（四段式：交付物/自检/未决取舍/证据）。
- worker 回报后由我打开产物核对（浅/深截图、控制条、对比切换、文件体积/打包校验），再整理给 owner。

## 阶段 2：高保真 HTML 预览稿

按 [references/html-preview.md](references/html-preview.md) 执行，要点：先分档（新页面/大改版用 `docs/design/shared/` 公共底座；小微调局部补丁）；锁定真实 `1920×1280` 舞台、浅/深双主题、「适配宽度 / 100% 原始像素」切换；页面只引用公共底座（目标 `< 35 KB`）；用 `docs/design/tools/bundle-inline.mjs` 打包单文件并全部 PASS；审阅批注与轻调参操作、归档到 `docs/design/` 的命名/索引/历史版本规则均在该参考中。

## 阶段 3：实现与真实截图审计

实现前读最近页面实现与 `ui/design/` 原语；缺变体先扩 `ui/design/` 并补测试，不在业务页拼样式。规则一律按 [DESIGN.md](../../../DESIGN.md) §02–§07 与 [nsh-design-guides](../nsh-design-guides/SKILL.md) 执行。

**本项目真实治理案例（改前先对照防复发）**：

- `#187` 十页四态视觉验收（[docs/validation/issue-179.md](../../../docs/validation/issue-179.md)）当场发现 F1 成就未选 UID 空态缺唯一主 CTA、F2 米游社未授权主任务用了次按钮、F3 已拥有角色创建 UID 用了次按钮；这类“主任务不够重 / 空态没下一步”只能靠真实截图审计发现。
- `#176`（`e1964f9`）清零 P0 并加固门禁；`#178/#181–#186/#199` 收敛排版原语、等宽数字、伪图标、窄窗溢出、共享分页/弹窗；2026-12-17 UI/UX 治理（`c7d122f`）集中修复宽窗整行拉伸（新增 `max_w`、`HERO_MAX_HEIGHT` 与有限宽输入）、折叠区、三层列表、空闲 `Notice::info` 等共性缺陷。
- `scripts/check-static.ps1` 现为零豁免门禁：TSX 颜色/字号/间距/圆角/伪图标/高危 `Dialog` 绕过与文档断链均直接失败；`scripts/capture-ui.ps1 -Seeded` 覆盖默认 `1920×1280` 宽屏 `light/dark` 双主题两视图（20 张全页截图）。不要为过门禁造新豁免。

### 真实截图审计（必须实际渲染并逐张打开看）

仅跑无头单测或 `App.test.tsx` 不能证明视觉排版正确；必须实际渲染并**打开图片逐张看**。截图脚本自带隔离临时数据目录与离线夹具，输出默认在已忽略的 `.scratch/ui-review/<page>/`，证据不提交。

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
3. **逐组核对规范**：按 [DESIGN.md](../../../DESIGN.md) §02–§07 与 [nsh-design-guides](../nsh-design-guides/SKILL.md) 的 `Accessibility checklist`、`Finishing checklist`、`Design review checklist` 逐组检查——双主题、7 档字号、无负字距、等宽数字、3 层列表、4px 网格、`<= 6px` 圆角、无竖条选中、限宽输入/按钮不拉伸、`1920×1280` 宽屏居中限宽与三档宽度铺展、最小窗口约束下零横向溢出/截断/重叠、展开/收起侧栏、五态完整、键盘焦点与图标按钮名称、GLOSSARY 文案与技术词零泄露、动效频率闸门与 `reduce_motion()`。任何一组的失败都阻断交付。
4. **减法与 AI 味清查**：每屏只留一个焦点；逐条删掉填缝小字、重复指标/副标题/状态条、空闲提示、卡片套卡片与无信息增量的装饰。重点核查四类高频模板感（源自 oil-ui `shoot.mjs` 机械 lint 的人工版）：同屏 `>= 3` 块各自加框/投影或 `>= 4` 张灰底填充白卡（本仓还明令禁投影）；同屏/同列表重复同色状态或告警胶囊；正文/列表字重 `>= 600` 泛滥或大号指标数字全员加粗；`>= 3` 个装饰性彩底小图标圆壳。报出来先删/降权，确属业务必需才保留并在交付说明写明理由。
5. **说出口的结果要核实**：按钮与状态声称“已保存 / 已导入 / 已导出 / 已移除”时，用现有交互测试或隔离启动核对原值重新打开仍在、失败原地标出且保留输入、重试不重复；做不到就明写未验证，不拿静态截图冒充交互通过。

## 阶段 4：定稿交接与实装截图验收

按 [references/handoff-acceptance.md](references/handoff-acceptance.md) 执行，覆盖：

- **定稿交接**：目标与范围、定稿预览稿路径/索引条目、必须实现的关键规则、数据能力边界与前置项、允许取舍（ALIGNMENT-NOTES）、验收标准与证据要求、门禁要求、文档同步；含交接消息模板。
- **实装截图验收与复核**：先读规则与定稿条目 → 逐张打开 light/dark 与关键状态截图 → 对照预览稿与 DESIGN/清单 → 缺陷分级（阻塞/非阻塞/取舍确认）→ 给「通过放行」或「阻塞缺陷清单」结论 → 修复后复核。
- 结论用语、模板与容易漏检项（有图必显、同屏唯一实心主按钮、七元素图标、文案/双主题/布局/守卫回归）均以该参考为准；验收通过不等于 owner 最终验收，关键取舍仍走待拍板项。

## 阶段 5：独立视觉评审协议（有隔离且能看图的子 Agent 时）

- **何时派**：新页面、整页改版或选定方向完成代表性页面后派一轮（单页也派）；存量页只做润色时按 DESIGN.md 对齐规范、不打分；小修不派。先自查截图并确认静态门禁通过，再交接。
- **交接物料**：当前版本截图（受影响页面 `1920×1280` 浅/深双主题两张，或按需补充其他状态证据，注明视口/主题）、用户原始任务与约束（Windows 桌面工作台、既有纸白终端双主题、不换色板/字族/图标库）、选定方向的一句话；需要时附 DESIGN.md 摘录或相邻页面基线截图。**不给**源代码、为自己做法辩护的说明、之前评审的分数；证据须是当前版本，未改动状态可沿用并注明。
- **评审者职责**：只读，不改文件、不生成新方向、不启动其他评审者、不猜不存在的文件/行号。读 [DESIGN.md](../../../DESIGN.md)、[GLOSSARY.md](../../../GLOSSARY.md) 与 [nsh-design-guides](../nsh-design-guides/SKILL.md) 后，按影响从大到小输出简洁结构化清单：
  - 每条写成 `[阻断/改进 N] 位置：现象 → 修完可验收的结果`；阻断项只收违反规范/清单、挡任务、读不清、缺状态或明显默认模板做法者，先列阻断再列改进，各最多 5 条（优先 Top 3–5）。
  - 若首屏骨架仍是通用模板或主任务三秒说不清，第一条写“重做”，点名区块与原因，不在被否定的骨架上列修补建议。
  - 倒数第二行写“保留：……”，点名一两处修改时不能磨平的辨识度或有效选择。
  - 末尾给出明确结论：对 Accessibility / Finishing / Design review 三组清单逐组“通过 / 需修”，未看到或无法验证的内容写“未验证”，只有静态截图不得声称交互或动效已通过。
- **主 Agent 处理**：按影响顺序改；第一条是“重做”就回到方向卡/骨架重选，不逐条修补；把“太挤 / 层级不清”落成具体的间距、字号字重、令牌或原语调整；保留项记进交付说明，改时别修平；与用户锁定的品牌或 DESIGN.md 冲突的建议，写明一句理由后不采纳；审美僵持且无可见收益时保留最佳版本并停止循环。无隔离子 Agent 或不能看图时，对着截图按本协议自查，并在交付里写“未独立评审”；没有实际画面时写“未验证实际视觉”，不打分。

## 阶段 6：门禁回归与交付报告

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
| 只跑单测或 `LayoutHarness` 就交付 | 布局契约不证明视觉层级、对比与对齐正确（`#187` 的三处主 CTA 问题就是截图发现的） | 必须跑 `capture-ui.ps1 -Seeded` 并打开图逐张看 |
| 只看单视口/单主题或忽略宽屏布局 | 默认 `1920×1280` 宽屏下三档限宽与网格列数失衡会出现明显偏窄、孤行或过度拉伸；最小窗口仍要守住 `760×600` 防溢出写法 | 双主题宽屏截图全覆盖 + `max_w` / 限宽档位 + `action_row()` + 限宽输入 + `.min_w(px(0.0))` / `.flex_wrap()` |
| 主任务/空态用次按钮或没有下一步 | `#187` F1–F3：成就空态无 CTA、社区未授权与已拥有角色创建 UID 主任务不突出 | 空态给唯一主引导 CTA，同一决策组只留一个 `primary_button*` |
| 用装饰补“高级感”：胶囊眉标、彩色圆底图标、卡片套卡片、重复状态胶囊、正文粗体泛滥 | 模板感来源；纸白终端 + 纯平发丝边容不下装饰堆叠 | 减法与去重复；每屏一个焦点，语义色只给真实状态 |
| 选中态用前缘竖条/单侧边框，或 ACCENT 实心+白字 | 破坏圆角轮廓且与主操作抢权重（DESIGN.md §04） | 只用 `NAV_ACTIVE_BG` + `NAV_ACTIVE_INK` 表面并声明 `selected` |
| 硬编码颜色、`rgb()`/`hsl()`、7 档外字号、4px 外间距、超过 6px 圆角 | 静态门禁零豁免直接失败，双主题与对比度易失控 | 只消费 `ui/design/` 令牌与共享原语；缺角色先扩 `ui/design/` 并补测试与 DESIGN.md |
| 空闲时渲染 `Notice::info("暂无…")`、复读副标题、同页第二条状态行 | 占位噪音，`check-static.ps1` 已拦截“暂无…”横幅 | 空闲返回 `None`；信息只出现一次，状态条唯一 |
| 把 oil-ui 的 Web 工具/风格私货整包搬进来：生图主视觉、多字族多色板、滚动叙事、弹簧/布局过渡、`shoot.mjs`/`motion_check.mjs` 脚本或第三方风格库 | 本项目是 Rust + NSH 自绘 Windows 桌面工具，不是营销落地页，且不引入外部 skill 脚本 | 只借流程理念：方向卡、对比、三秒测试、减法、只读评审；设计阶段高保真稿/方向对比页用 `docs/design/shared/` 公共底座 + [references/html-preview.md](references/html-preview.md) + `bundle-inline.mjs` 并归档 `docs/design/`，实装截图与门禁仍用 `capture-ui.ps1` + 既有门禁；不整包复制第三方内容 |
| 文案出现内部技术词、客套话、emoji 字符图标、中文负字距、数字缺 `.tabular_nums()` | `FORBIDDEN_PLAYER_JARGON`、GLOSSARY 与排版规则会判失败；玩家看不懂 | 用规范玩家名称与动作化按钮；图标只用 `icon_svg`；数字链式 `.tabular_nums()` |
| 评审只给源码/自辩或凭截图猜交互，没看图却报“已通过” | 失去独立性或伪造证据；静态图不能证明动效/流程 | 交接只给截图、任务与约束；没派/没看就写“未独立评审”或“未验证实际视觉”；交互另用测试/隔离启动核实 |
| 启动真实游戏、写真实数据目录或改主检出 | 污染真实用户数据；按 AGENTS.md 只能隔离运行 | 截图/测试用脚本自带临时目录与离线夹具，人工运行只走 `./scripts/dev-launch.ps1`，不留临时文件 |

## 参考资料

- [references/html-preview.md](references/html-preview.md) —— 高保真可交互 HTML 预览稿、`docs/design/shared/` 公共底座、审阅批注工具条、打包与归档。
- [references/handoff-acceptance.md](references/handoff-acceptance.md) —— 定稿交接清单/模板与实装 1920×1280 浅/深截图验收、复核、阻塞缺陷清单。
- [references/oil-ui-adoption.md](references/oil-ui-adoption.md) —— 参考项目 `oil-oil/oil-ui` 的逐条采纳/改写/舍弃结论、来源 commit 与 MIT 许可说明（仅研究借鉴，未复制其文件或脚本）。
- [genshin-go-ui-rules](../genshin-go-ui-rules/SKILL.md)、[docs/design/README.md](../../../docs/design/README.md) —— owner 拍板记录、设计归档索引与定稿清单。
- [DESIGN.md](../../../DESIGN.md)、[ui/design/tokens.ts](../../../ui/design/tokens.ts)、[ui/design/components.tsx](../../../ui/design/components.tsx)、[nsh-design-guides](../nsh-design-guides/SKILL.md)、[nsh](../nsh/SKILL.md)。
- [docs/validation/issue-179.md](../../../docs/validation/issue-179.md) 与 `#176` / `c7d122f` 提交记录 —— 本次 UI/UX 治理真实案例来源。
