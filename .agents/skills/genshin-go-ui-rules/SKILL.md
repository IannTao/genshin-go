---
name: genshin-go-ui-rules
description: >-
  Genshin-Go owner 拍板记录与权威指针：浅色米色+琥珀金、路线 B 原语升级、有图必显、
  七元素图标、HTML 预览稿 1920×1280 与公共底座、动效优先级与 NSH 0.12.0 约束。
  本 skill 不复制 DESIGN.md/tokens 规范数值、速查表或门禁清单；规范、验收与流程按指针执行。
metadata:
  authority_order: DESIGN.md「权威来源与冲突仲裁」
  repo_root: .
  motion_note: .agents/skills/nsh-design-guides/references/motion-gate.md
  position: owner 拍板档案 + 规范/流程指针；规范与验收标准不在此复制
---

# Genshin-Go UI/UX Owner 拍板记录与权威指针

本 skill 只保存 owner 已拍板决定与必要指针；规范数值、组件规格、动效参数与门禁清单以 [DESIGN.md](../../../DESIGN.md)「权威来源与冲突仲裁」指向的文档、令牌与脚本为准，本 skill 不另立规范、数值或权威顺序。

## 权威与流程指针

- **权威顺序与冲突裁决**：只在 [DESIGN.md](../../../DESIGN.md)「权威来源与冲突仲裁」定义；本文件与任何 skill/README 只引用它。
- **规范与令牌**：[DESIGN.md](../../../DESIGN.md)、[ui/design/tokens.ts](../../../ui/design/tokens.ts)、[ui/design/components.tsx](../../../ui/design/components.tsx)、[GLOSSARY.md](../../../GLOSSARY.md)。
- **验收清单**：[nsh-design-guides](../nsh-design-guides/SKILL.md) 与 [checklists.md](../nsh-design-guides/references/checklists.md) 的 Accessibility / Finishing / Design review checklist，以及 [motion-gate.md](../nsh-design-guides/references/motion-gate.md)。
- **设计流程单一入口**：[ui-design-workflow](../ui-design-workflow/SKILL.md)（预览稿/打包/归档见 [references/html-preview.md](../ui-design-workflow/references/html-preview.md)；定稿交接与实装截图验收见 [references/handoff-acceptance.md](../ui-design-workflow/references/handoff-acceptance.md)）。
- **门禁与架构护栏**：命令与职责见 [AGENTS.md](../../../AGENTS.md)、[scripts/check-static.ps1](../../../scripts/check-static.ps1)（含 `-SelfTest`）与 [docs/architecture/README.md](../../../docs/architecture/README.md)；不在此复述门禁清单。

### 动效专项优先级

动效判断与实现按以下顺序（数值与审查标准只在指针文档/源码中维护）：

1. [DESIGN.md](../../../DESIGN.md) §07 与 [ui/design/motion.ts](../../../ui/design/motion.ts) 的 Motion Inventory、频率闸门与参数常量；
2. [GLOSSARY.md](../../../GLOSSARY.md) 文案约束与 [motion-gate.md](../nsh-design-guides/references/motion-gate.md) 的频率闸门/时长/缓动/物理硬约束；
3. NSH `0.12.0` 真实原生 API（禁止套用 Web DOM / CSS `@keyframes` / Framer Motion / GSAP 代码示例）；
4. 社区动效与手感 skill（`emil-design-eng`、`improve-animations`、`choreograph`、`gestures`、`make-interfaces-feel-better`、`better-motion`、`apple-design`）：仅吸收正向物理手感、触发源锚定、连续悬停零延迟、可打断性与慢放审计方法论，是否可用取决于运行环境，仅作方法论参考，不覆盖仓库规范。

## owner 拍板记录（按日期）

- **2026-12-28 浅色主题方案 1**：浅色主题改为「原神标准米色 + 琥珀金」（不再是旧绿白色），深色主题（冷石板）保持不变。色彩与主题令牌改动必须同步核对 `ui/design/tokens.ts`、`DESIGN.md §02` 与 `App.test.tsx` 双主题明度分层及 WCAG 对比度门禁。
- **2026-12-27 预览稿公共底座**：后续所有新页面与微调默认采用 `docs/design/shared/` 轻量公共底座（内置默认收起的「审阅批注 & 轻调参」工具条）+ `docs/design/tools/bundle-inline.mjs` 打包单文件供聊天内嵌；区分大改版与小微调，小微调直接局部补丁，不再重跑全量摸底或重写 150 KB 单文件。
- **2026-12-27 设计稿统合**：全部 29 份 HTML 高保真设计稿统合至 `docs/design/`（顶层 13 份最新定稿 + `archive/` 16 份历史 + `docs/design/README.md` 索引，对应 `#297`–`#310`）；后续新定稿按需同步。
- **2026-12-27 模型分工（团队约定）**：仅 UI/UX 设计阶段（页面诊断、高保真 HTML 预览与视觉评审）用 agy-helium（`--agent antigravity --model gemini-4-helium`）；开票、开发实现等非设计任务交 opencode。
- **2026-12-26 全站硬规则「有图必显」**：凡展示角色、圣遗物、武器、天赋、命座、养成材料、经验书、摩拉等各类游戏物品，必须同步展示对应物品图片；**元素筛选统一用七元素图标替代纯文字名称**。
- **2026-12-26 路线 B 原语升级**：不整包引入 ELY NSH Shadcn（避免 360 组件重依赖与编译膨胀），按 MIT 协议参照其 shadcn/Vercel 视觉与交互标准（#0118 StepIndicator、Dialog/Popover/Switch/Button/Badge/Progress/Table 等）逐批升级自有共享原语，映射至米色+琥珀金浅色与冷石板深色双主题（6px 圆角、中文桌面紧凑尺寸）。
- **2026-12-26 预览稿真实比例**：所有 HTML 高保真预览稿锁定内部应用画布真实 `1920×1280`，通过等比缩放适配聊天宽度，同时提供「适配宽度 / 100% 原始像素」切换。

## 冲突处理与更新

- 发现设计文档互相打架或文档与代码不一致：按 [DESIGN.md](../../../DESIGN.md)「权威来源与冲突仲裁」先落地，同时列出冲突与证据交 owner 裁决；不擅自合并改写。
- 新增语义令牌/共享原语：先在 `ui/design/` 补齐并加 TSX 测试或视觉证据，同步 `DESIGN.md`，再回页面使用。
- owner 新拍板/新全站规则：先在本文件带日期记录；规范变化同步 `DESIGN.md`（及 tokens 等真源），流程变化同步 [ui-design-workflow](../ui-design-workflow/SKILL.md)，归档索引变化同步 [docs/design/README.md](../../../docs/design/README.md)。
