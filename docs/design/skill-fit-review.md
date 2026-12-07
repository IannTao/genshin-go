# 设计类 Skill 适配评估报告（Genshin-Go）

> **评估范围**：10 个社区热门设计类 Skill + 2 个 GitHub 设计 Skill 仓库（共 12 项）  
> **评估基线**：Genshin-Go Windows 桌面工作台（Rust + NSH）、`.agents/skills/nsh-design-guides/`、`DESIGN.md`（参照 `IannTao/design-md`）、`docs/design/fig-vs-app-style-gaps.md`（参照 `IannTao/figgap`）、`docs/genshin-go.fig`  
> **核查方式**：第 11 项 `Leonxlnx/taste-skill` 与第 12 项 `pbakaus/impeccable` 已直接拉取并核对 GitHub 仓库一手 `README.md`、`SKILL.md` / `SKILL.src.md` 及核心 `reference/*.md`；其余 10 项结合上游公开文档与 `SKILL.md` 机制评估。  
> **约束**：本文仅做取舍评估与落地建议，不安装任何外部 Skill，不修改代码、`DESIGN.md` 或 `.fig`。

---

## 一、核心判断前提：先看项目已有什么、缺什么

评估外部设计 Skill 前，必须先明确 Genshin-Go 的四个客观事实，否则极易把「适合网页营销页」的工具误装进桌面工作台：

1. **产品是高密度操作型 Windows 桌面工作台（Operate 模式），不是营销网站（Persuade 模式）**  
   核心界面是启动器首页、游戏下载/安装管理、米游社签到与授权、角色/背包/祈愿/成就/资料库表格与卡片，追求信息扫描效率、层级克制与状态明确，不需要滚动叙事、大画幅摄影图或「每屏一个 section」。
2. **技术栈是 Rust + NSH，没有浏览器、DOM 与 CSS 变量**  
   UI 在 `crates/workbench` 中通过原生函数（`button()`、`selectable_button()` 等）和 Rust 常量（`AdaptiveColor::rgb(...)`：`PAPER`、`SURFACE`、`CARD`、`BORDER`、`INK`、`MUTED_INK`、`ACCENT`、`CONTROL` 等）构建。任何依赖 Playwright/Chrome 无头浏览器检测、CSS Custom Properties、Tailwind 类名扫描或 Claude Stop Hook 跑 Node 脚本的机制都无法直接工作。
3. **Windows 中文排版存在物理边界**  
   系统实际承载大量中文与数字（UID、抽数、版本号、时间戳）。Windows 微软雅黑（`Microsoft YaHei`）与常见中文字体缺少 `450` 等细腻字重，且**中文严禁加负字距**；NSH 当前也不依赖多层 `box-shadow` 做立体层级，而是按 `DESIGN.md` 用 `1px #ebebeb` 发丝边框区分容器。
4. **项目已有两块强设计基石，真正缺的是「多 Agent 执行与评审协议」**  
   - **已有规范层**：`DESIGN.md` 已经锁定目标视觉（Vercel 风格黑白纸基调、4px 网格、圆角收敛 2/6/9999、8 档字号、Geist Sans + Noto Sans SC / Geist Mono、现有常量映射）；`docs/design/fig-vs-app-style-gaps.md` 已量化 69 条现状差距。
   - **已有框架层**：仓库内置了 `.agents/skills/nsh-design-guides/`（1,736 行规范），已涵盖 NSH `ui` 分层、Token 唯一来源、交互状态（hover/pressed/focus/selected/disabled/loading）、Motion inventory、数据密集视图、中英文文案规范、无障碍检查表、Finishing checklist 与 Design review checklist。
   - **真正缺口**：多 agent worker 按 spec 改 UI 时，缺少一套**精确的修正词汇表**（避免「再精致一点」这类模糊指令）、**结构化的 UI 验收打分/分级清单**（P0–P3、认知负荷、漂移归因），以及**解决当前 69 条差异的视觉层级重构规则**（如页头重复大标题、选中态抢主按钮权重、纯文本堆叠无分组、混用 NSH 默认 `theme()` 灰块）。

> **总原则**：对多 agent 协作项目而言，**「锁死边界的规则与审查词汇」远比「鼓励审美发散的灵感库」有价值**。任何会鼓励 worker 自行发明配色、字体、圆角或动效的 Skill，对 Genshin-Go 都是负收益。

---

## 二、12 项评估总览表

| # | 名称 | 分类 | 结论 | 核心理由（一句话） | 建议处理方式 |
|---|---|---|---|---|---|
| 1 | **Frontend Design** | 视觉与排版 | **不适合** | 面向绿地网页审美发散，与 `DESIGN.md` 锁定规范冲突 | 不引入 |
| 2 | **Top Design** | 视觉与排版 | **不适合** | 面向品牌官网与沉浸式网页动效，违背桌面工作台克制原则 | 不引入 |
| 3 | **Refactoring UI** | 视觉与排版 | **适合** | 视觉层级/留白/按钮降权规则与实现无关，直击当前 69 条差距痛点 | 抽取无 CSS 规则，融入自研审查/重构指引 |
| 4 | **Web Typography** | 视觉与排版 | **不适合** | 绑定 Web Fonts、`clamp()` 与西文排版，水土不服 Windows 中文桌面 | 不引入 |
| 5 | **UI UX Pro Max** | 视觉与排版 | **不适合** | 行业查表式风格生成器，不支持 NSH，破坏统一视觉规范 | 不引入 |
| 6 | **Theme Factory** | 主题与设计系统 | **不适合** | 10 套 PPT/网页换皮主题，与单一品牌基调冲突 | 不引入 |
| 7 | **Design** | 主题与设计系统 | **不适合** | Logo/海报/PPT/UI 大杂烩，信噪比低、稀释规范上下文 | 不引入 |
| 8 | **Design System** | 主题与设计系统 | **部分适合** | 三层令牌架构可治「混用 `theme()`」顽疾，但须彻底去 CSS 化 | 只借三层令牌原则，映射到 Rust `AdaptiveColor` 与 `ui` 层 |
| 9 | **Extract Design System** | 主题与设计系统 | **不适合** | Playwright 抓公开网站导出 CSS 变量，项目无 CSS 且已有 `DESIGN.md` | 不引入 |
| 10 | **Microinteractions** | 交互细节 | **部分适合** | 「触发-规则-反馈-循环」闭环模型有用，但须去掉 CSS 动效并与 `nsh-design-guides` 去重 | 仅抽取状态闭环检查点，补足桌面任务反馈 |
| 11 | **Leonxlnx/taste-skill** | GitHub 仓库 | **不适合** | 一手源码确认是公司营销落地页专用 + Node/Chrome Stop Hook 强绑定 | 严禁安装；仅借「截图自查闭环」思想用 NSH 落地 |
| 12 | **pbakaus/impeccable** | GitHub 仓库 | **部分适合** | CLI/检测器全绑 Web，但其设计词汇表 + `Operate` 模式 + `critique`/`polish`/`distill`/`harden` 极具价值 | **严禁整包安装**；拆解改写为仓库内原生审查与精修 Skill |

---

## 三、逐条详细评估

### 分类一：视觉与排版

#### 1. Frontend Design（前端视觉设计，≈204.5k）—— **不适合**
- **来源与机制**：Anthropic 官方 `anthropics/skills` 下的 `frontend-design`。引导 agent 像设计工作室主美一样，为每个需求写 4–6 色自定义色板、字体搭配与反模板化页面方案，默认面向 React / HTML / Tailwind。
- **为什么不适用本项目**：
  - 它解决的是「从 0 到 1 防止 AI 做出千篇一律网页」；而 Genshin-Go 的视觉方向已由 `DESIGN.md` 和 `docs/genshin-go.fig` 明确定义。
  - 在多 worker 并行改不同页面（首页、祈愿、角色、米游社）时，鼓励「辨识度与独特配色」会导致页面间风格漂移，直接违背 `DESIGN.md` 的「黑白纸终端、除终端绿外不加装饰色」纪律。
  - 与内置 `.agents/skills/nsh-design-guides` 的「Clarity before personality / Consistency by construction」原则冲突。

#### 2. Top Design（高水准网页设计，≈2.9k）—— **不适合**
- **机制**：综合数字设计工作室方法，强调大胆排版对比、沉浸式首屏、动效编排与品牌叙事。
- **为什么不适用本项目**：
  - 典型面向营销官网（Persuade / Experience 模式），与桌面工具的紧凑信息密度（`DENSITY: compact`）、快速操作路径目标相反。
  - 其核心卖点（复杂动效编排、滚动触发、流体大字号）高度依赖 Web CSS/JS 能力，NSH 原生桌面端既不鼓励也不需要这类「仪式感」。

#### 3. Refactoring UI（界面视觉重构，≈2.9k）—— **适合**
- **机制**：提炼自 Adam Wathan & Steve Schoger 的系统化 UI 改善方法论：先灰度建层级再上色、靠字重/明度而非只靠字号拉层级、按亲疏关系设间距、主/次/三级按钮视觉降权、减少无意义的卡片与边框嵌套、数据对齐与表单分组。
- **为什么适合本项目**：
  - 几乎全部核心法则都是**实现无关的视觉设计原则**，可直接用于指导 Rust + NSH 布局代码改造。
  - **高度对症本项目当前真实痛点**（对照 `docs/design/fig-vs-app-style-gaps.md`）：
    - 解决「同页出现两个 24px 大标题」（如 D2 游戏管理、E1 米游社）的层级打架；
    - 解决「选中态/标签全用实心主色 + 白字，抢走主操作按钮权重」的主次失衡；
    - 解决「角色/背包/米游社纯文本堆叠缺乏视觉分组」的信息可读性问题；
    - 解决「卡片暖白/无描边/混用灰块」的表面层级混乱。
- **落地注意（轻量裁剪）**：
  - **不要照搬**其中依赖 CSS 双层 `box-shadow`、Tailwind 阴影阶梯和西文细字重对比的示例（本项目用 `1px #ebebeb` 发丝边框替代投影，Windows 中文主要靠 `400/500/600` 与 `#171717/#4d4d4d/#666666` 三档明度建立层级）。
  - 建议抽取核心原则，合并进仓库内自研 UI 精修/审查规则，而非直接装一份带大量 Tailwind 示例的原版文件。

#### 4. Web Typography（网页字体与排版，≈2.9k）—— **不适合**
- **机制**：专注 Web 字体配对、Google Fonts / `@font-face` 加载策略、FOUT/FOIT 优化、`clamp()` 流体字号、西文行长与字距调优。
- **为什么不适用本项目**：
  - 约 70% 内容绑定 Web 字体加载与响应式流体排版，NSH 桌面端没有 `@font-face`，且工作台需要固定字号阶梯（`DESIGN.md` 已定死 8 档固定字号），而非随窗口缩放的 `clamp()`。
  - 其余西文排版经验（衬线/无衬线混搭、多档细微字重、大标题负字距）在 Windows 中文环境下反而容易踩坑（微软雅黑/`Noto Sans SC` 缺少中间字重，中文负字距会粘连糊字）。
  - 少数对本项目有用的规则（等宽数字对齐、行高与字号阶梯、禁用过小字号），`DESIGN.md` 第 02 节与 `nsh-design-guides` 的 Typography 章节已全部覆盖。

#### 5. UI UX Pro Max（综合 UI 与 UX 设计助手，≈158.9k）—— **不适合**
- **来源与机制**：GitHub `nextlevelbuilder/ui-ux-pro-max-skill`，内置 Python BM25 脚本 + CSV 规则库（行业风格、配色板、Google Fonts 配对、图表建议），支持 React/Next/Vue/Tailwind/Flutter/SwiftUI 等 22 个栈，定位是「输入行业描述，自动拼出一套设计方案」。
- **为什么不适用本项目**：
  - 本项目不需要每次按行业查表生成新风格（Glassmorphism、Bento、Neumorphism 等全是噪音），只需严格执行既有 `DESIGN.md`。
  - 技术栈清单不含 NSH / Rust 桌面端，且附带独立 Python 查询脚本与庞大 CSV，增加工具维护面却无法提供精准的 NSH 语义。

---

### 分类二：主题与设计系统

#### 6. Theme Factory（主题工厂，≈204.5k）—— **不适合**
- **来源与机制**：Anthropic 官方 `anthropics/skills` 下的 `theme-factory`，内置 10 套预设配色与字体主题（面向演示文稿、报告、HTML 落地页），并支持一键换肤。
- **为什么不适用本项目**：
  - Genshin-Go 是单一品牌、固定视觉基调（浅色黑白纸 + 深色自适应分支）的桌面软件，不需要 10 套预设换皮。
  - 预设字体与装饰色板直接违反 `DESIGN.md` 的色板收敛要求。

#### 7. Design（综合设计，≈158.9k）—— **不适合**
- **机制**：横跨品牌定位、Logo、图标、横幅、社媒物料、PPT 与 UI 的大而全设计技能。
- **为什么不适用本项目**：
  - 绝大部分内容与桌面工作台代码实现无关。把这种宽泛的大杂烩加载进编码 worker 上下文，只会稀释 `DESIGN.md` 和 `nsh-design-guides` 的指令优先级，降低规则遵循率。

#### 8. Design System（设计系统，≈158.9k）—— **部分适合**
- **机制**：教授如何建立「基础令牌（Primitive）→ 语义令牌（Semantic）→ 组件令牌（Component）」三层体系，规范组件 API、视觉尺度与 CSS 变量治理。
- **为什么部分适合**：
  - **可保留的价值**：三层令牌思维与「禁止展示层写裸色值/混用第三方默认主题」的治理框架，正好对症 Genshin-Go 当前的代码债务——`fig-vs-app-style-gaps.md` 已明确指出 `crates/workbench` 混用自定义 `PAPER/CARD/ACCENT` 与 NSH 默认 `theme()` 灰块，且 `playtime.rs` / `plugins.rs` 各自散落了不同的危险红与风险色常量。
  - **必须改写的部分**：原版 Skill 深度绑定 CSS Custom Properties（`--color-surface-primary`）、W3C DTCG JSON、Style Dictionary 与 Web 样式表，这些在 NSH Rust 代码中都不存在。
- **怎么改造后可用**：
  - 不安装原版 Skill，将其「三层令牌收敛规则」翻译为 **Genshin-Go Token 治理约定**，直接落在 Rust `crates/workbench` 的 `ui::tokens` 层（基础调色板常量 → 语义 `AdaptiveColor` → 组件态 token，并明文禁止业务页直接调用 NSH 默认 `theme()` 颜色或硬编码十六进制）。
  - 注意与 `.agents/skills/nsh-design-guides` 的「Establish the app's design system first」对齐，不另造第二套命名体系。

#### 9. Extract Design System（设计系统提取，368）—— **不适合**
- **机制**：通过 Playwright 无头浏览器读取公开 URL（或前端源码）的计算样式，导出 `raw.json`、`tokens.css` 与 `DESIGN.md`。
- **为什么不适用本项目**：
  - 目标对象是网页和 CSS，无法解析 NSH 原生渲染或 `.fig` 文件。
  - 本项目已通过更可靠的路径完成了这件事：目标规范已有 `DESIGN.md`（从 Refero/Vercel 参考图人工核校转录），旧稿与代码差异已有 FigCraft 产出的 `docs/design/fig-vs-app-style-gaps.md`。
  - 如未来偶发需要从某公开参考网站采样，可在临时调研时单次使用，无需常驻项目。

---

### 分类三：交互细节与平台规范

#### 10. Microinteractions（微交互设计，≈2.9k）—— **部分适合**
- **机制**：围绕 Dan Saffer 的「触发（Trigger）→ 规则（Rules）→ 反馈（Feedback）→ 循环与模式（Loops & Modes）」四段模型设计按钮按压、开关切换、进度提示、加载与错误恢复等细小交互。
- **为什么部分适合**：
  - **可保留的价值**：四段模型完全跨平台，对 Genshin-Go 桌面高频操作极具指导意义——例如「启动游戏」点击后到进程拉起前的防连点与过渡态、「游戏下载/安装」的进度轨与暂停/重试反馈、「米游社签到/代理开关」的即时确认与失败回滚。
  - **必须改写/防冲突的部分**：
    - 放弃原版中所有 CSS `transition`、`@keyframes`、`hover` 悬停位移/阴影放大示例；
    - 本项目内置的 `nsh-design-guides` 已有极其完整的 `Interaction states`、`Feedback and overlays` 和 `Motion`（含强制 Motion inventory 与 `reduceMotion()` 约束）。
- **怎么改造后可用**：
  - 不独立安装，仅抽取「触发-即时反馈-长任务中态-完成/失败回滚-防重复触发」5 条状态闭环检查项，挂入 UI 审查清单中，与 `nsh-design-guides` 的 Motion 规范互补而不重述。

---

### 分类四：设计类 GitHub 仓库（已核读一手源码）

#### 11. Leonxlnx/taste-skill（≈103.8k）—— **不适合**
- **一手核读依据**：已直接读取仓库 `README.md` 与 `skills/taste-skill/SKILL.md`（v2.5.1，`name: design-taste-frontend`）及 `references/` 目录清单。
- **源码真实面貌（与简介的关键落差）**：
  1. **定位极其垂直于公司营销官网**：`SKILL.md` 开篇即定义目标是「打造 `figma.com` 与 `x.ai` 级别的公司网站（company websites / landing pages）」。其 9 条最高优先级 House Rules 包括：**每屏严格只放一个 section（1440×900）**、**图片下方禁止任何文字说明**、**每页必须带 hero 入场动画和 1–2 个 dealt moment 创意桥段**、**真实摄影图与版权底栏**、**390/320 手机端单列全宽按钮**、**地址只写街区不写门牌号**。这整套规范对 Windows 桌面启动器/工作台完全错位。
  2. **工具链强绑定 Node 22+ / Chrome 无头浏览器 / Claude Stop Hook**：其 `SKILL.md` frontmatter 直接注入了 `hooks.Stop`，强制运行 `scripts/gate.mjs`、浏览器截图器 `scripts/inspect.mjs`、`perf.mjs` 与图库拉取 `scripts/assets.mjs`。在 Rust + NSH 桌面仓库中安装它，不仅所有门禁脚本零作用，Stop Hook 还会反复失败或干扰正常交付。
  3. **少量通用规则已被更优来源覆盖**：其中 `One system`（单一按钮/卡片/圆角家族、嵌套不超过两层）、`no slop copy`（文案不说空话）与「渲染后看图再修（Look-and-Fix）」理念本身很好，但前两者在 `nsh-design-guides` 与 `impeccable` 中都有更贴合桌面应用的表达，后者应通过 `nsh run` 截屏 + `nsh-design-guides` Finishing checklist 实现，而不是装一个网页浏览器 gate。
- **结论**：**不适合，严禁安装**。

#### 12. pbakaus/impeccable（≈90.8k）—— **部分适合（高价值拆解源，严禁整包安装）**
- **一手核读依据**：已直接读取 `README.md`、`skill/SKILL.src.md` 及核心 playbook（`craft-floor.md`、`operate.md`、`critique.md`、`critique-rubric.md`、`polish.md`、`distill.md`、`harden.md`）。
- **哪些部分不适用（必须彻底剥离）**：
  1. **CLI 与机械检测器全为 Web/HTML/CSS 服务**：`npx impeccable install`、62 条确定性 slop detector、`impeccable shot` / `measure align`、`live` 浏览器点选与编辑 hooks 全部依赖 HTML/CSS 与浏览器。其 README 明确注明 native 模式仅覆盖 `ios` / `android` / `adaptive`（SwiftUI / Compose / RN / Flutter），**不支持 Windows 原生桌面或 Rust + NSH**；且其 `init` / `document` 会自动改写 `PRODUCT.md` / `DESIGN.md`，且默认含遥测与目录拉取（`impeccable.style`），与本项目严格受控的 `DESIGN.md` 冲突。
  2. **部分默认规则与 `DESIGN.md` 直接冲突**：例如 `craft-floor.md` 中的「禁止 section 编号 01/02」「禁止 eyebrow 眉标」「卡片圆角 12–16px」「小控件用 pill」「禁止系统字体作展示字」「用 `clamp()` 流体字号」——这些要么针对营销页，要么与 `DESIGN.md`（圆角 6px、允许眉标与等宽大写标签、Windows 中文字体回退）相悖。
- **哪些部分极有价值（最值得本项目改造吸收）**：
  1. **清晰区分 `Operate`（操作型应用）与 `Persuade`（营销页）模式**（`reference/operate.md`）：明确指出应用界面的失败不是「不够炫」，而是「无意义的标新立异（strangeness without purpose）」——主张单一字体族、固定字号阶梯、克制主色（仅用于主操作/当前选中/状态指示）、骨架屏优于居中转圈、空状态引导下一步、交互过渡 150–250ms、拒绝无意义页面入场编排、不滥用弹窗。这与 Genshin-Go 的桌面工作台定位几乎 100% 契合。
  2. **结构化的多 Agent 指令词汇表**（`SKILL.src.md`）：协调者/老板对 worker 下达任务时，不再说「界面太丑/太乱/再改改」，而是用确定动作词对应确定 playbook：
     - `critique`：启发式 UX 评审与打分；
     - `polish`：不换风格、只做交付前收口（先将漂移分为四类：**缺失 token / 一次性手写件 / 概念不匹配 / 局部缺陷**，再按「阻断功能 → 缺失状态 → 系统漂移 → 视觉微调 → 代码清理」5 级顺序修补）；
     - `distill`：给拥挤页面做减法（去冗余容器、去卡片套卡片、减决策项）；
     - `harden`：边界硬化（超长中文/路径/UID 溢出、空态、大列表 1000+ 抽卡记录、防连点并发、离线/API 错误、窗口缩放）；
     - `clarify`：精简模糊文案与报错提示；
     - `quieter` / `bolder`：精确调低噪音或拉开主次对比。
  3. **现成可用的审查标尺**（`reference/critique-rubric.md`）：包含**认知负荷 8 项检查表**（工作记忆 ≤4 项、单一焦点、分块、渐进披露、6 类常见违规）+ **10 项启发式 40 分制评分带** + **P0–P3 严重度分级**（判断口诀：「用户会为此提工单/问客服吗？会则至少 P1」）+ **多角色走查**（熟练用户 / 键盘无障碍用户 / 边界破坏者）。非常适合改造为 Genshin-Go 的 UI Reviewer 检查表。
- **改造方式**：**绝不执行 `npx impeccable install`**；只以 Apache 2.0 协议为参考，手工提炼上述 3 块纯方法论，去掉全部浏览器命令、CLI 脚手架与冲突规则，改写为一份轻量、无外部依赖的仓库内 Skill（例如 `.agents/skills/ui-review-and-polish/SKILL.md`）。

---

## 四、Web/CSS 规则 vs NSH 原生桌面端边界对照

这 12 项设计类 Skill 绝大多数生于 Web/CSS 生态。为了防止 worker 在落地时把网页习惯带偏到 Rust + NSH 代码里，必须明确划分**可直接复用**与**必须改写/放弃**的边界：

### 1. 与实现无关的通用设计原则（可直接吸收）
- **信息层级与视觉减法**（Refactoring UI + `impeccable/distill`）：每页唯一主焦点与主操作；同级标题不重复；先用黑白灰与间距建立层级，再放极少量功能色；严禁卡片套卡片。
- **Operate 模式克制准则**（`impeccable/operate`）：桌面工具追求「可信赖的熟悉感」；主色只给主操作、当前选中与语义状态；拒绝为「看起来像动效」而加的页面入场动画。
- **系统化审查协议**（`impeccable/critique` + `polish`）：认知负荷 8 项、P0–P3 严重度分级、漂移四分类（缺 token / 一次性手写 / 概念不匹配 / 局部缺陷）、五级修复优先级。
- **边缘状态与交互闭环**（`impeccable/harden` + `Microinteractions`）：空态、加载态、错误可恢复提示、大列表性能、防重复点击、超长路径/中文截断与窗口缩小不溢出。
- **三层令牌治理思想**（`Design System`）：原始色值只进调色板定义，界面层只读语义与组件态 token，禁止混用默认框架灰块。

### 2. 绑定 Web/CSS/浏览器的规则（必须改写或放弃）

| Web/CSS 生态常见规则 | 在 Genshin-Go（NSH + Windows 中文）的处理 | 原因与替代方案 |
|---|---|---|
| CSS 变量 `--var` / Tailwind class / DTCG JSON | **必须改写** | 改写为 Rust `crates/workbench` 的 `AdaptiveColor` 常量与 `ui` 封装组件变体（`variant`/`size`），页面层禁止直接写色值或调用默认 `theme()` |
| 多层 `box-shadow` 柔和阴影建层级 | **放弃** | NSH 桌面端按 `DESIGN.md` 使用 `1px #ebebeb` 发丝边框 + `#fafafa`/`#ffffff` 底色差区分层级，阴影仅留给浮层/弹窗（如支持） |
| Playwright / Chrome 无头浏览器截图、DOM slop detector、Stop Hook | **放弃** | 无浏览器 DOM；改用 `nsh run` 实机/窗口截图 + `nsh-design-guides` 的 Finishing checklist 人工/agent 核验浅深双色与最小窗口尺寸 |
| Google Fonts / `@font-face` / 流体 `clamp()` / `450` 细字重 / 标题负字距 | **放弃** | 桌面端固定 8 档字号（`DESIGN.md`）；中文走 `Noto Sans SC` / `Microsoft YaHei` 回退；严禁对中文标题加负字距；数字/UID/日志统一等宽字体 |
| 营销落地页布局（一屏一 section、全宽摄影 Hero、滚动视差、390px 移动端断点） | **放弃** | 桌面工作台固定侧栏 + 内容区，关注默认窗口 `1040×720` / 设计画板 `1320×870` 及窄窗折行，不按手机落地页切屏 |
| `impeccable` 默认圆角 `12–16px`、禁 eyebrow 眉标、禁编号 | **放弃（以 `DESIGN.md` 为准）** | 冲突时一律以 `DESIGN.md` 为最高优先级（常规圆角固定 `6px`、允许等宽大写眉标与标签） |

---

## 五、推荐落地顺序与执行形态

在「不增加外部工具依赖、不与已有 `nsh-design-guides` 和 `DESIGN.md` 打架」的前提下，建议只落地 **1–3 项高杠杆改造**，其余全部放弃：

### 第一优先级（立刻值得做）：改写 `pbakaus/impeccable` 的词汇表与审查体系 → 仓库内自研审查/精修 Skill
- **落地形式**：新建 `.agents/skills/genshin-go-ui-review/SKILL.md`（约 150–250 行，零外部脚本、零 Hook、零遥测），供 **UI Reviewer** 和 **执行 UI 精修的 Worker** 读取。
- **具体内容**：
  1. 声明优先级铁律：`DESIGN.md`（长什么样） > `nsh-design-guides`（NSH 怎么写与无障碍/状态底线） > 本 Skill（怎么审、怎么改）。
  2. 吸收 `impeccable` 的 **6 个核心操作词**（`critique`、`polish`、`distill`、`harden`、`clarify`、`quieter`）及其精简 playbook，全部限定在 **Operate 桌面工作台模式**。
  3. 内嵌 `critique-rubric` 的 **认知负荷 8 项 + P0–P3 严重度分级** 与 `polish` 的 **四类漂移归因**（缺 token / 一次性手写件 / 概念不匹配 / 局部缺陷），让审查意见可直接转成 Issue 或精准改动。
  4. 明确标注「禁止用浏览器脚本；视觉验证以运行窗口浅/深色截图 + `nsh-design-guides` Finishing checklist 为准」。

### 第二优先级（紧随其后，结合 69 条差距修复）：抽取 `Refactoring UI` + `Microinteractions` 状态闭环 → 塞进上述自研 Skill 的检查清单
- **落地形式**：**不单独再建两个 Skill**，直接作为「视觉层级重构规则」与「桌面交互闭环检查」两个短章节（各 8–12 条）合并进第一步的 `genshin-go-ui-review/SKILL.md`，减少 agent 加载多个设计 Skill 时的注意力分散。
- **解决的具体问题**：
  - 用 `Refactoring UI` 规则批量指导修复 `docs/design/fig-vs-app-style-gaps.md` 中的层级重复、选中态过重、纯文本堆叠、卡片嵌套问题；
  - 用 `Microinteractions` 四段闭环检查启动游戏、下载进度、签到、代理切换、祈愿导入等长/短操作的状态反馈与防连点。

### 第三优先级（配合代码重构做）：将 `Design System` 三层令牌原则写入 `DESIGN.md` 第 07 节或 `CODING_STANDARDS.md`
- **落地形式**：**不做成 Skill**，而是在后续收敛 `crates/workbench` 样式代码时，把「调色板 → 语义 `AdaptiveColor` → 组件态 token；禁止业务页裸写 hex 或回退 NSH 默认 `theme()`」固化为 `DESIGN.md` 第 07 节补充条文或 `CODING_STANDARDS.md` 的 UI 门禁条款（甚至配合简单源码 grep 检查，防止新 PR 再次引入默认 `theme()` 灰块或散落危险色）。

### 明确不建议引入的清单（共 8 项，及统一理由）
- **不要装** `Frontend Design`、`Top Design`、`UI UX Pro Max`、`Theme Factory`、`Design`、`Leonxlnx/taste-skill`：这 6 项的共同问题都是**面向绿地网页/营销站做风格发散或换皮**。Genshin-Go 已经定好视觉规范，多 worker 协作需要收敛而非发散；其中 `taste-skill` 还带有强绑定 Chrome 的 Stop Hook，装入即坏。
- **不要装** `Web Typography`、`Extract Design System`：这 2 项的共同问题是**强绑定 Web Fonts / CSS 变量 / Playwright**，既无法服务 Rust + NSH，又在 Windows 中文字体规则上存在误导风险。
- **特别提醒**：任何外部仓库（包括最推荐拆解的 `pbakaus/impeccable`）都**不要通过 `npx` 整包安装**，避免引入 Web 专用 Hook、自动改写 `DESIGN.md` 的脚本以及与本仓库 `nsh-design-guides` 互相覆盖的冗余指令。
