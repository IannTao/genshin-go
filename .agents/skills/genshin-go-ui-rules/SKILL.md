---
name: genshin-go-ui-rules
description: >-
  Genshin-Go 全站 UI/UX 硬规则与权威顺序：owner 拍板记录（米色+琥珀金浅色、路线 B 原语升级、有图必显、
  七元素图标、HTML 预览稿 1920×1280 与公共底座）、DESIGN.md / tokens.ts / GLOSSARY.md 规范要点、
  令牌同步三处核对、动效频率闸门与动效 skill 优先级、NSH 0.12.0 约束与收口检查清单。
  用于任何页面设计、预览稿修改、实装实现检查、视觉验收或规则冲突裁决前加载。
metadata:
  authority: DESIGN.md (repo root) + ui/design/tokens.ts + GLOSSARY.md + nsh-design-guides
  repo_root: .
  motion_note: .agents/skills/nsh-design-guides/references/motion-gate.md
  position: 设计/验收规则速查与 owner 拍板档案；规范与验收标准唯一权威仍是 DESIGN.md、ui/design/tokens.ts、GLOSSARY.md 与 nsh-design-guides
---

# Genshin-Go 全站 UI/UX 硬规则与基线

本 skill 是设计 / 预览 / 验收时的规则速查与 owner 拍板档案。**规范与验收标准的唯一权威仍是仓库根目录的 [DESIGN.md](../../../DESIGN.md)、[ui/design/tokens.ts](../../../ui/design/tokens.ts)、[GLOSSARY.md](../../../GLOSSARY.md) 与 [nsh-design-guides](../nsh-design-guides/SKILL.md)（含 [references/motion-gate.md](../nsh-design-guides/references/motion-gate.md)）**；本 skill 不另立色板或数值，发现不一致时以仓库规范为准并显式上报。

> 本套 skills 是设计阶段流程与验收细则补充，与既有 [nsh-design-guides](../nsh-design-guides/SKILL.md)、[ui-design-workflow](../ui-design-workflow/SKILL.md) 等 skill 共存；流程或规则冲突按下方权威顺序执行并上报 owner 裁决，不擅自合并改写。

## 权威与优先级（冲突时自上而下）

1. **owner 最新拍板**（聊天 / 待拍板项，如 Orca Needs you；本 skill 下方「owner 拍板记录」带日期）
2. **仓库 [DESIGN.md](../../../DESIGN.md) + [ui/design/tokens.ts](../../../ui/design/tokens.ts) + [ui/design/components.tsx](../../../ui/design/components.tsx) + [GLOSSARY.md](../../../GLOSSARY.md)**
3. **仓库 [nsh-design-guides](../nsh-design-guides/SKILL.md)**（Accessibility / Finishing / Design review checklist、motion-gate；上游 `references/design-guides.md` 与仓库冲突时以 `Genshin-Go Overrides` 与 DESIGN.md 为准）
4. **本套 skills 的流程补充**（方法，不覆盖以上规范）

**动效专项优先级**：DESIGN.md / tokens.ts → GLOSSARY + [motion-gate.md](../nsh-design-guides/references/motion-gate.md)（键盘与日均 100+ 次高频路径严守 `0ms`、常规 `< 300ms`、弹窗/抽屉/Toast `≤ 350ms`、禁 `ease-in`、禁 `scale(0)`、必须响应 `reduceMotion()`）→ NSH `0.12.0` 真实原生 API（禁止套用 Web DOM / CSS `@keyframes` / Framer Motion / GSAP 代码示例）→ 社区动能与手感 skill（`emil-design-eng`、`improve-animations`、`choreograph`、`gestures`、`make-interfaces-feel-better`、`better-motion`、`apple-design`；只吸收正向物理手感、触发源锚定、连续悬停零延迟、可打断性与 10% 慢放审计方法论；是否可用取决于运行环境，仅作方法论参考，不覆盖仓库规范）。仓库内动效结论与实现以 `DESIGN.md`、[motion-gate.md](../nsh-design-guides/references/motion-gate.md) 与 `ui/design/motion.ts` 为准。

## owner 拍板记录（按日期）

- **2026-12-28 浅色主题方案 1**：浅色主题改为「原神标准米色 + 琥珀金」（不再是旧绿白色），深色主题（冷石板）保持不变。色彩与主题令牌改动必须同步核对 `ui/design/tokens.ts`、`DESIGN.md §02` 与 `App.test.tsx` 双主题明度分层及 WCAG 对比度门禁。
- **2026-12-27 预览稿公共底座**：后续所有新页面与微调默认采用 `docs/design/shared/` 轻量公共底座（内置默认收起的「审阅批注 & 轻调参」工具条）+ `docs/design/tools/bundle-inline.mjs` 打包单文件供聊天内嵌；区分大改版与小微调，小微调直接局部补丁，不再重跑全量摸底或重写 150 KB 单文件。
- **2026-12-27 设计稿统合**：全部 29 份 HTML 高保真设计稿统合至 `docs/design/`（顶层 13 份最新定稿 + `archive/` 16 份历史 + `docs/design/README.md` 索引，对应 `#297`–`#310`）；后续新定稿按需同步。
- **2026-12-27 模型分工（团队约定）**：仅 UI/UX 设计阶段（页面诊断、高保真 HTML 预览与视觉评审）用 agy-helium（`--agent antigravity --model gemini-4-helium`）；开票、开发实现等非设计任务交 opencode。
- **2026-12-26 全站硬规则「有图必显」**：凡展示角色、圣遗物、武器、天赋、命座、养成材料、经验书、摩拉等各类游戏物品，必须同步展示对应物品图片；**元素筛选统一用七元素图标替代纯文字名称**。
- **2026-12-26 路线 B 原语升级**：不整包引入 ELY NSH Shadcn（避免 360 组件重依赖与编译膨胀），按 MIT 协议参照其 shadcn/Vercel 视觉与交互标准（#0118 StepIndicator、Dialog/Popover/Switch/Button/Badge/Progress/Table 等）逐批升级自有共享原语，映射至米色+琥珀金浅色与冷石板深色双主题（6px 圆角、中文桌面紧凑尺寸）。
- **2026-12-26 预览稿真实比例**：所有 HTML 高保真预览稿锁定内部应用画布真实 `1920×1280`，通过等比缩放适配聊天宽度，同时提供「适配宽度 / 100% 原始像素」切换。

## 视觉与规范要点速查（以 DESIGN.md 为准）

| 维度 | 规则 |
| --- | --- |
| 视口 | 默认/主视口 `1920×1280`；最小窗口 `760×600` 仍守零横向溢出/截断/重叠；顶层页限宽 `CONTENT_NARROW_MAX_WIDTH=1120` / `CONTENT_MAX_WIDTH=1440` / `CONTENT_WIDE_MAX_WIDTH=1600`，宽屏居中限宽、不整行拉伸 |
| 主题 | 浅色 = 原神标准米色 + 琥珀金；深色 = 冷石板；只用语义令牌（TSX 用 `p()`，禁 `theme()`/`black()`/硬编码色值；预览稿用 `--gg-*` 令牌）；颜色不作为唯一状态提示；所有主题色在 style 闭包里响应式读取以支持双主题切换重绘 |
| 排版 | 7 档字号 `11/12/13/14/16/20/30px`；字重只用 `600/500/400`（无 700）；正文 `13/14px`；无负字距；数字/时间/UID/统计 `tabular-nums`；中文界面用系统无衬线回退 |
| 间距/圆角/层次 | `4px` 网格；圆角只 `2/4/6px`（胶囊 `999` 仅限 `ui/design/components/` 内语义类）；纯平 `1px` 发丝边、**零投影**；三层容器 `PAPER → Card → SURFACE/CONTROL/SUBTLE_CELL_BG` + `Hairline`，**禁卡片套卡片** |
| 选中态 | 只用 `NAV_ACTIVE_BG` + `NAV_ACTIVE_INK` 表面并声明 `selected`；**禁前缘竖条/单侧边框/ACCENT 实心白字** |
| 主次操作 | 同一视口/同一决策组最多 1 个 `primary` 实心主按钮；空态给唯一主引导 CTA；次操作 `Button variant="secondary"` 或安静链接；独立动作放 `ActionRow`，按钮/输入框绝不铺满整行（限宽输入）；危险确认走 `ConfirmDialog destructive` / `variant="danger"` |
| 图标/徽标/物品图 | 图标只用 `ui/design/icons.ts` 的 Lucide `stroke-width=2` 常量（禁 emoji/字符伪图标/生图插画/彩色装饰图标壳）；`RarityIcon` 拥有 1–5 星槽、`PillBadge`/`RarityBadge`/`StatusDot` 拥有胶囊与圆点，业务 TSX 不自造；**游戏物品必须显示真实官方图**（`IconRef` / `ui/iconLoader.ts` / `NativeIcons` 真实来源，管线规则与禁止事项见 [docs/architecture/icon-pipeline.md](../../../docs/architecture/icon-pipeline.md)），展示游戏物品时同时给对应图像 |
| 文案 | 遵循 `GLOSSARY.md` 规范玩家用语；**Copy gate 四问**：① 复读页面/卡片标题或控件？删；② 解释显而易见的操作（「点击后可…」「开启后将…」「保存后立即生效」）？删；③ 泄露实现（缓存/懒加载/离线占位/默认折叠/保存间隔/开发主机/隔离数据目录/UID 隔离）？删；④ 空态是教程？压成一句原因 + 唯一主 CTA。只保留高风险确认后果、可操作错误/禁用/只读原因、真实元数据 |
| 数据密集界面 | 历史明细/日历/大量校验默认收进 `DisclosureSection`（默认收起）；列表行三层（标题→正文→元信息）；空闲不渲染「暂无…」横幅；表格/列表数字等宽；弹窗/浮层安全默认（`ConfirmDialog`/`ContentDialog`，焦点归还） |
| 弹性与 DPI | 弹性容器内文本/子容器补 `flex:1, minWidth:0` 或 `flexWrap:'wrap'`；长路径/长名称给完整内容入口；兼容 Windows 100%/125%/150% 文本缩放，不写死截断中文的窄宽度 |
| 动效 | 频率闸门：键盘、100+/天、功能数据路径 `0ms`；中频微反馈 `≤160ms`；偶发浮层 `150–250ms`、退场快于进场；总上限 `<300ms`（弹层/抽屉/Toast `≤350ms`）；`ease-out`（禁 `ease-in`）、禁 `scale(0)`、浮层从 `scale(0.95)+opacity:0` 起步；按压 `scale(0.97)`（图标 `0.95`）`100–160ms`；高频导航/页签/筛选/键盘路径保持 `0ms`；全部守卫 `reduce_motion()`/`reduceMotion()`；Motion Inventory 登记 |
| 机制边界 | TSX 业务界面用 `ui/design/components.tsx` 共享原语（`PageHeader`/`ToolbarCard`/`PageTabs`/`FilterChip`/`SelectableButton`/`QuietLink`/`SelectControl`/`FormRow`/`Hairline`/`Button`/`IconButton`/`ToggleSwitch`/`SegmentedControl`/`Dialog` 等）或 `nsh/base` 语义控件；业务 TSX 不手写颜色覆盖/裸 `AlertDialog`/`Dialog` |

## 门禁与证据

- 仓库门禁（由开发方/实现 worker 跑，验收时核对结果）：`./scripts/check-static.ps1`（零豁免：硬编码色、7 档外字号、4px 外间距、>6px 圆角、伪图标、高危 Dialog 绕过、文档断链、动效/主题红线，以及 `scripts/check-architecture.ps1` 的 C1–C8 架构护栏、`scripts/check-seams.ps1` C9 seam 护栏与 `check-dead-code.ps1`/`check-native-types.ps1 -Check`）、`nsh check`、`cargo test --locked --workspace --lib`、`./scripts/capture-ui.ps1 -Seeded -Page <page>`（1920×1280 浅/深双主题截图）、`./scripts/check-windows.ps1 -Fast` / 全量（集成窗口串行跑；根 `*.test.tsx` 与根/夹具 `.windows` 隐藏真实窗口测试均按文件隔离运行）。
- 架构文档、禁止事项、护栏清单与失败修复指引总入口：[docs/architecture/README.md](../../../docs/architecture/README.md)；C9 seam/删除测试见 [docs/architecture/seams.md](../../../docs/architecture/seams.md) 与 [docs/agents/seam-review-checklist.md](../../../docs/agents/seam-review-checklist.md)；审阅机械项与判断性标准见 [docs/agents/reviewer-checklist.md](../../../docs/agents/reviewer-checklist.md)。
- 视觉证据：必须打开真实截图逐张看（预览稿看 HTML 自身双主题/缩放；实装看 1920×1280 浅/深截图与重点状态）。测试通过不证明视觉对齐/对比度正确。
- 收口检查清单（`nsh-design-guides`）：逐组汇报「通过 / 已修 / 未验证」——
  - Copy gate（四问）
  - Accessibility checklist（语义标签、键盘焦点、对比度、图标按钮 `label`+`tooltip`、安全弹窗焦点归还）
  - Finishing checklist（纯平零投影、≤6px 圆角、7 档字号、4px 网格、同屏唯一实心主按钮、五态、双主题截图逐组核对、有图必显）
  - Design review checklist + Motion gate（频率闸门、ease-out、退场更快、reduce motion、静态图不冒充交互/动效通过）

## 冲突处理

- 发现设计文档互相打架或文档与代码不一致：列出冲突与证据交 owner 裁决（待拍板项），不擅自合并改写；按权威顺序先落地并说明。
- 任何新增语义令牌/共享原语：先在 `ui/design/` 补齐并加 TSX 测试或视觉证据、同步 `DESIGN.md`，再回页面使用。
- 本 skill 更新时机：owner 新拍板、新全站规则、或仓库规范变更时，先更新本文件（带日期）与受影响阶段 skill、仓库规范文档（如 `DESIGN.md`；并同步 `docs/design/README.md`）。
