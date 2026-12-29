---
name: uiux-design-method
description: >-
  Genshin-Go UI/UX 设计方法总入口：从页面只读诊断、方向探索、高保真可交互 HTML 预览稿、
  定稿交接开发，到 1920×1280 双主题真实截图验收与复核的完整流程。用于 owner 提出新页面、
  页面改版、UI/UX 优化、视觉评审、设计稿对齐或实装验收请求时先加载并按阶段路由。
metadata:
  companions: uiux-page-audit, uiux-html-preview, uiux-handoff-acceptance, genshin-go-ui-rules
  authority: owner 拍板 > DESIGN.md / tokens.ts / GLOSSARY.md > nsh-design-guides > 本套 skills
  position: 设计阶段流程与验收细则补充；规范与验收标准唯一权威仍是 DESIGN.md、ui/design/tokens.ts、GLOSSARY.md 与 nsh-design-guides
---

# Genshin-Go UI/UX 设计方法（总入口）

本 skill 只负责**路由与共通纪律**。具体步骤按任务类型加载对应 companion skill，不要在入口里重复细则。

> **定位**：本套 skills 是设计阶段流程与验收细则补充，不另立色板、字号或数值；规范与验收标准的唯一权威仍是仓库根目录 [DESIGN.md](../../../DESIGN.md)、[ui/design/tokens.ts](../../../ui/design/tokens.ts)、[GLOSSARY.md](../../../GLOSSARY.md) 与 [nsh-design-guides](../nsh-design-guides/SKILL.md)（含 [motion-gate.md](../nsh-design-guides/references/motion-gate.md)）。与既有 [ui-design-workflow](../ui-design-workflow/SKILL.md) 等流程 skill 共存，发现流程或规则冲突先上报 owner 裁决，不擅自合并改写。

## 任务分流

| 任务 | 走哪条路径 |
| --- | --- |
| 新页面、整页改版、owner 说「逐条优化 / 不好看 / 太挤 / 像模板」 | `uiux-page-audit`（只读诊断 + 方向探索）→ `uiux-html-preview`（高保真稿 v1→vN）→ `uiux-handoff-acceptance`（定稿交接） |
| 已定方向后的精修（v2/v3…）或按 owner 批注改稿 | `uiux-html-preview` → 把新版本/改动点回给 owner |
| 小微调：改文案、调一个数量/间距、删指定元素、复用现有样式，或审阅导出的 Markdown 清单 | `uiux-html-preview` 的「小微调局部补丁」路径：只改目标位置，不重跑全量摸底、不重写整份单文件 |
| 「Genshin-Go开发负责人」发来分支阶段验收 / 复核请求 | `genshin-go-ui-rules` + `uiux-handoff-acceptance` 的「实装截图验收」：逐张看图后回「通过放行」或「阻塞缺陷清单」 |
| 定稿后要求设计文档归档 / 索引同步 | `uiux-html-preview` 的「归档到 docs/design」 |
| 全站规则、主题令牌、动效/原语取舍 | `genshin-go-ui-rules` |

## 共通纪律

- **先对齐设计稿再实现**：功能落地前先用可交互 HTML 高保真预览稿（在 Orca 等支持内嵌预览的协作环境可直接发给 owner 查看）对齐页面骨架、信息层级、主次操作与交互流；必要时先出 2–3 套布局方向对比页。owner 拍板后再交接开发。
- **不直接改业务代码**：本角色只做只读诊断、设计稿、批注整理与视觉验收；实现交给「Genshin-Go开发负责人」协调开发完成。
- **worker 模型分工（团队约定）**：仅 UI/UX 设计阶段（页面诊断、高保真 HTML 预览、视觉评审）派出的 worker 用 agy-helium（`--agent antigravity --model gemini-4-helium`）；开票、开发实现等非设计阶段交 opencode。
- **只读红线**：诊断与设计阶段仓库 `git status` 必须保持干净（`docs/design/` 定稿归档除外，且需 owner 同意/明确要求）；不启动真实游戏、不写真实数据目录。
- **权威顺序**：owner 最新拍板 → 仓库 [DESIGN.md](../../../DESIGN.md) / [ui/design/tokens.ts](../../../ui/design/tokens.ts) / [ui/design/components.tsx](../../../ui/design/components.tsx) / [GLOSSARY.md](../../../GLOSSARY.md) → [nsh-design-guides](../nsh-design-guides/SKILL.md)（含 motion-gate）→ 本套 skills。发现规范互相打架先列出冲突交 owner 裁决，不擅自合并。
- **证据纪律**：只汇报实际打开看过的截图与实际跑过的命令；没看就写「未验证 / 未独立评审」；静态截图不能冒充交互、持久化或动效已通过。
- **结论用语固定**：验收结论只有「**通过放行**」或「**阻塞缺陷清单（截图路径 + 偏差项）**」；可取舍与建议单列，不与阻断项混写。
- **产物落点**：
  - 定稿高保真稿 → 仓库 `docs/design/<name>.html`，索引 `docs/design/README.md`，历史版本 `docs/design/archive/`（若当前分支尚无这些设计产物，先向 owner / 设计侧确认所在分支，不擅自新建空壳）。
  - 聊天内嵌单文件副本 → 在仓库根目录运行 `node docs/design/tools/bundle-inline.mjs <input> <output>`，输出到聊天 scratch 或新文件名，不覆盖定稿。
  - 实装验收截图 → 仓库已忽略的临时目录 `.scratch/ui-verify/<issue>-<slug>/`（或仓库外临时目录），在回复里给完整路径。
- **待 owner 拍板事项**：关键取舍（方向选择、是否接受某降级/取舍、跨规范冲突）用待拍板项（如 Orca 的 Needs you 项）交 owner 拍板；不要把待拍板事项静默当成定论。

## 交付物骨架（每种阶段的固定产出）

1. **诊断/方向阶段**：逐条诊断（`XX-01` 编号）+ 数据能力边界结论 + 方向卡 +（按需）2–3 套方向对比页 HTML 路径 + 推荐顺序与理由。
2. **高保真预览阶段**：可交互 HTML 路径（或单文件聊天副本）+ 版本号 + 本版改了什么 + 审阅方式（开启「审阅批注」工具条批注/改文案/轻调参/导出 Markdown 清单）+ 未决取舍。
3. **定稿交接**：预览稿路径 + 采用方案/版本 + 必须实现的关键规则 + 允许取舍（ALIGNMENT-NOTES）+ 需截图的页面/状态/主题 + 对应 issue。
4. **实装验收/复核**：结论（通过放行 / 阻塞缺陷清单）+ 证据截图路径 + 取舍确认 + 非阻塞建议 + 收口检查清单结果 + 未验证边界。

## 贯穿规则

所有阶段先加载 [genshin-go-ui-rules](../genshin-go-ui-rules/SKILL.md)：有图必显、七元素图标、路线 B 原语、米色+琥珀金浅色 / 冷石板深色双主题、令牌同步三处核对、动效频率闸门与优先级。
