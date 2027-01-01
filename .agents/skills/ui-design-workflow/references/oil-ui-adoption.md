# oil-ui 规则逐条对照：采纳 / 改写 / 舍弃记录

> **研究来源**：<https://github.com/oil-oil/oil-ui>，检出提交 `456e6cf29db8a19c5d709aaedd8f11e5b03448c0`（2026-12-16，仓库 `SKILL.md` 标注版本 0.37.0）。
> **许可**：MIT License（Copyright (c) 2026 oil-oil）。本次只把仓库克隆到仓库外临时目录做只读研究，**未复制其代码、脚本、assets、字体、文案或 skill 目录进本仓库**；下面的规则均按 Genshin-Go / Rust + NSH 自绘 Windows 桌面工作台重写。若未来需要直接复用其任何文本或脚本片段，须按 MIT 附带版权与许可声明。
> **本项目基线**：[DESIGN.md](../../../../DESIGN.md)、[ui/design/](../../../../ui/design/)、[.agents/skills/nsh-design-guides/SKILL.md](../../nsh-design-guides/SKILL.md)、[GLOSSARY.md](../../../../GLOSSARY.md)、[scripts/capture-ui.ps1](../../../../scripts/capture-ui.ps1)、[scripts/check-static.ps1](../../../../scripts/check-static.ps1)、[docs/validation/issue-179.md](../../../../docs/validation/issue-179.md) 与本次 UI/UX 治理提交（`#176` `e1964f9`、`c7d122f` 等）。

## 结论摘要

- **采纳为流程原则**：先定方向再写代码；主角/主动作唯一；模糊词翻译成可观察决定；目标视口真实截图；三秒测试与遮字/盲看；去重与减法；只读独立评审（证据、约束与规范交接，不给源码/自辩）；核实界面说出口的结果；过程文件与正式交付隔离。
- **按 NSH / Genshin-Go 改写**：六行方向卡、方向对比（改用仓库 `docs/design/shared/` 公共底座 + [html-preview.md](html-preview.md) 的高保真 HTML 方向对比页，`docs/design/tools/bundle-inline.mjs` 打包，定稿归档 `docs/design/`；实装截图仍用 `capture-ui.ps1`）、视觉审计项（改用 `capture-ui.ps1 -Seeded` 双主题宽屏两视图 + `LayoutHarness` 契约 + WCAG 单测 + 人工审图）、评审输出（以 DESIGN.md / nsh-design-guides 三组清单的“阻断/改进/保留/未验证”收口，而非网页打分制）、过程目录（沿用已 gitignore 的 `.scratch/ui-review/`）、交付说明五件事。
- **因载体与体裁舍弃**：所有 Web/CSS/JS 实现与工具（`build_explorer.py`、`shoot.mjs`、`motion_check.mjs`、`curate-media.mjs`、生图/录屏/素材脚本、更新检查）、每方向不同字体/色相/材质引擎、落地页说服型骨架、滚动叙事/GSAP/Lenis/一镜到底/视差、小游戏“过程即玩法”、实时 3D/视频、弹簧物理表与多字族多色板、移动端/触控视口；以及与本仓库固定设计系统冲突的“自由重定品牌视觉”。动效以 [motion-gate.md](../../nsh-design-guides/references/motion-gate.md) 频率闸门为唯一裁剪依据。
- **配套 skill 处理**：`oil-ux` 的流程原则（先写办成结果、减少必要决定、确认在后果前、中断恢复、部分成功标注）在本仓已由 DESIGN.md §06 五态契约、高危确认合同与既有交互测试承担，不另装 skill，只作为方向卡第 1–2 行与状态清单的提醒；`oil-motion-effect` 的 CSS/弹簧/脚本体系不采用，仅其“不要用一刀切 `0.01ms` 抹平 reduced-motion、弹层可打断且焦点归还、侧栏收放不挤压文字”等工程底线与现有 `reduce_motion()` / `confirm_dialog` / 侧栏单次 `LayoutAnimation` 一致，遇到相关改动回看 nsh-design-guides。

## 逐条对照表

| # | oil-ui 规则 / 流程（来源） | 结论 | Genshin-Go / NSH 落地与理由 |
| --- | --- | --- | --- |
| 1 | 任务分流：小改动直接改；新页面/重设计走轻路径；存量项目先分清优化/流程/新功能；规范冲突先列给用户（`SKILL.md` 选择范围） | 采纳并改写 | 写入本 skill「何时使用」表；门禁与规范按 [DESIGN.md](../../../../DESIGN.md)「权威来源与冲突仲裁」执行，本 skill 不裁决规范数值；发现规范文档与实现不一致时按该权威顺序执行并显式上报 |
| 2 | 轻路径第 1 步写六行：用户与任务、主角与主动作、基线与偏离、方向、字体色彩主视觉、动效与状态；只确认一次（`references/light-path.md`） | 改写采纳 | 保留六行结构与“写不出具体选择就是没想清”；字体/色彩/主视觉改为固定消费 `ui/design/` 的 7 档字号、双主题令牌、Lucide 图标与真实内容；主视口改为默认宽屏 `1920×1280`（最小窗口约束仍保留 `760×600`） |
| 3 | 模糊词必须翻译：高级/精致/简洁/克制等不得当理由（`design-direction.md`） | 采纳 | 原样写入方向卡第 4 行翻译表，并补本仓具体锚点（4px 脊线、2/4/6 圆角、7 档字号、语义色预算、频率闸门） |
| 4 | 定北极星、首屏唯一主角与唯一主动作、`主动作 → 对象变化 → 反馈`、其他动作降级（`design-direction.md`） | 采纳 | 写入方向卡第 2/4 行；与 DESIGN.md“同一视口/决策组最多 1 个主按钮”、五态与 §06 确认合同对齐 |
| 5 | 调性五刻度（能量/完成度/密度/分量/严肃度）、生成引擎（材质/场景/角色/设计运动/借媒介）、结构性突破、让人记住的一刻 | 部分舍弃/改写 | 工作台是固定“纸白终端”`Operate` 工具，不为每个方向换调性/材质引擎或制造品牌记忆点；只保留“从产品内容与任务出发选结构”的思路，允许的差异限定在骨架、分组、密度、主操作路径、渐进披露与文案结构 |
| 6 | 认品类、拆标杆：产品参考与交互参考分开，拿真实画面逐条拆 6–10 条，没图就标“未看图”（`design-direction.md`） | 改写采纳 | 参考集合改为现有工作台相邻页面与 Windows 桌面工具基线；要求指出真实文件/截图证据，不凭记忆写，不抓取外部网页做自动视觉拆解 |
| 7 | 显式探索：先用文字收敛候选，用户要看画面才做并排候选；候选共用产品事实与数据（`task-explore.md`） | 采纳并改写 | 写入本 skill「并排方向对比」；默认最多 3 个，共用 `seed_ui_fixture` 隔离夹具与真实长/短内容；文字能选定就不做画面 |
| 8 | 风格对比页 `build_explorer.py`、每候选独立 HTML、`manifest.json`、四项至多一项相同、灰度线框并排、480px 缩略与遮字盲看（`style-explorer.md`、`design-direction.md`） | 改写工具与差异项 | 保留“X 项差异/灰度/并排/480px 盲看/禁止换皮”方法；差异项由“骨架/字族/色相/主视觉”改为“首屏骨架/内容分组/主操作路径/密度”，因为字族色板在本项目固定；工具改用 `docs/design/shared/` 公共底座 + [html-preview.md](html-preview.md) 的高保真 HTML 方向对比页，按 `docs/design/tools/bundle-inline.mjs` 打包审阅、定稿归档 `docs/design/`；临时过程稿放 `.scratch/ui-review/<task>/`，不引入 oil-ui 的 `build_explorer.py` 脚本 |
| 9 | 每个方向独立生成概念子 Agent、主 Agent 选择、另一位评审者把关（`design-direction.md` 独立概念流程） | 舍弃 | 工作台方向不换视觉世界，候选差异来自信息架构与操作路径，本仓评审更需要真实截图审图；仅在用户明确要看多方向时才做 2–3 个同令牌候选 |
| 10 | 视觉语言：先整体焦点/构图/疏密再局部；同关系同间距；组内紧组间松；父布局管间距；“用块不用框”与主体融底；不对称可有理由（`visual-language.md`） | 采纳并覆写数值 | 理念并入实现检查点；具体值全部由 DESIGN.md：纯平 `1px BORDER` + `PAPER/SURFACE/CARD` 分层、无 `drop-shadow`、4px 网格、紧凑密度；不用网页“去掉所有边框”的自由发挥 |
| 11 | 字体：全页最多两字族；展示与正文 3.5–5× 字阶；中文主动控断行/孤字；正文 14–16 或高密度工具 13–14；行高 1.6–1.75；禁负字距；数字等宽（`visual-language.md`） | 改写采纳 | 采纳中文断行、可读性、无负字距、`tabular_nums()`、不固定高度裁字；字号严格限定 DESIGN.md 7 档（正文 13/14px、11px 仅非阅读眉标）；字族固定系统无衬线回退，不引入展示字/衬线/新字体包；行高保留 NSH 默认，不以负外边距压缩 |
| 12 | 示例数据要像真的：非整数指标、真实时间与长短名称、按钮写具体动作、复用同一虚构场景（`visual-language.md`） | 采纳 | 写入实现检查点与方向卡；本仓用 `crates/workbench/examples/seed_ui_fixture.rs` 生成隔离、真实且可复现的数据，不造假背书/假成功；界面文案遵守 GLOSSARY 与动作化按钮规范 |
| 13 | 色彩：Achromatic First、单色/双色体系、正反色块交替、每种颜色有固定角色、状态不只靠颜色（`visual-language.md`） | 改写 | 本仓不自由选新色板：采用 DESIGN.md 双主题纸白/冷石板令牌、终端绿 `ACCENT` 与限定业务语义色；采纳“颜色有角色、强调色预算、状态不只靠颜色、去色仍可读层级”，WCAG AA/1.4.11 由 `ui/design/tokens.ts` 调色板审校与 `App.test.tsx` 双主题对比度测试自动校验；色块交替属于落地页不适用 |
| 14 | 图标：默认 Lucide 会趋同，按方向选成熟库、统一画布与描边、禁字符/emoji 当功能图标、纯图标要有可访问名称、可点即像可点且状态不挤布局（`visual-language.md`） | 采纳并覆写选择 | 本项目已固定 [ui/design/icons.ts](../../../../ui/design/icons.ts) 与共享 `Icon`/`IconButton` 原语的 Lucide 风格内联 SVG（`stroke-width=2`、圆头圆角）与尺寸档位，不为方向换图标库；采纳禁字符/emoji 伪图标、`IconButton` 必配 `label` + `tooltip`、热区不随状态变尺寸；状态走共享令牌并通过键盘注册 |
| 15 | 控件语法：按钮/输入/标签/开关共享同一套圆角、面块、按下位移、选中表达与状态逻辑；陌生图标配文字；不给静态标签伪装可点（`visual-language.md`） | 采纳 | 由 [ui/design/components.tsx](../../../../ui/design/components.tsx) 与 DESIGN.md §04/§05 统一（按钮/输入原语、按压反馈、圆角上限、`NAV_ACTIVE_BG/INK` 选中）；业务页只组合原语 |
| 16 | 动效“每个界面先做三处动效”：主动作反馈、状态切换来路、首次出场；不留纯即时切换的未完成感（`motion.md`） | 舍弃并覆写 | 与仓库频率闸门直接冲突：键盘、100+/天导航/页签/筛选、功能数据必须 `0ms`，`None — instant swap` 是有效且优先答案；只保留主动作按压反馈、偶发浮层锚定展开（`scale(0.95)`）、退场快于进场、`reduce_motion()`，时长/缓动一律以 [ui/design/motion.ts](../../../../ui/design/motion.ts) 与 motion-gate 为准 |
| 17 | 弹簧物理“手感”表、界面共享元素/交叠/遮罩转场、滑入滑出方向、列表峰/离开/留下分别处理、500ms 级整页转场（`motion.md`） | 舍弃 | 本项目无 Web 路由/共享元素/滚动转场，工作台要即时稳定；确认弹窗等偶发浮层已由 DESIGN.md Motion Inventory 列明 `200ms` 进 / `150ms` 出、`0ms` 键盘；不新增弹簧、列表波次或整页转场 |
| 18 | 滚动叙事（首屏景深、字标收进导航、区块按内容出场、一镜到底、滑动驱动/触发、GSAP/Lenis/Snap Scroll）（`scroll-narrative.md`） | 舍弃 | 面向落地页/品牌页；本仓是固定视口桌面工作台，一级页面滚动由 `panel` 外层 `Scroll` 负责（DESIGN.md §05），不锁滚动、不做滚动驱动动画或平滑滚动库 |
| 19 | 说服型首屏 8 骨架（满版图压字、居中物件、画面即界面等）与“首屏咬合/结果切片/去重”（`direction-persuasion.md`） | 舍弃（仅借“去重复/单焦点/结果而非参数墙”） | 工作台按工具基线首屏直接给第一排内容/工作区与紧凑页头；不适用营销骨架或大留白叙事；“展示真实结果而非空口承诺”与 §06“说出口的结果要核实”一致 |
| 20 | 精准还原：先记参考视口、以构图/气质/字体层级为主、不逐像素纵向描红、清掉参考图占位伪字、补窄屏（`layout-and-viewport.md`） | 改写采纳 | 参考方是 DESIGN.md（结构/层级/令牌）与现有工作台相邻页面；运行态补齐默认 `1920×1280` 宽屏双主题、长内容/空/错误与 100/125/150% DPI，并保留最小 `760×600` 窗口防溢出约束，不补移动端/触控/虚拟键盘视口 |
| 21 | `shoot.mjs` 自动截图与机械 lint：控制台错误、坏图、横向溢出、可读性/对比度、键盘可聚焦、仅 hover 可见、4 类 AI 味触发项；证据/缩略图/序列图/对比图（`tools.md`、`visual-language.md`） | 改写工具 | 不引入 oil-ui 的 `shoot.mjs`/Chrome 自动化脚本；实装截图由本仓 `./scripts/capture-ui.ps1 -Seeded -Page <page>` 在隔离数据与离线夹具下用 NSH Windows 真实渲染出 `1920×1280` 浅/深双主题两视图 PNG，并校验截图比例、纯黑帧、页面限宽/居中与浅/深亮度；机械规则分别由 `check-static.ps1` 与 TSX/黄金截图契约承担；4 类 AI 味与可读性/对齐全靠评审者开图按本 skill 第 4 步人工审计（无自动视觉 linter，不能假装机器已查） |
| 22 | 独立视觉评审：全新界面/改版打分制 1–10、验收否决项、480px 三秒测试与遮字/同批盲看、首条可判“重做”、倒数第二行“保留”、最多 5 条问题+提升、存量只对齐规范不打分；主 Agent 不给源码与自辩、按影响改、防死循环（`visual-review.md`、`reviewer-manual.md`） | 改写采纳 | 有隔离子 Agent 时按本 skill 第 5 步派只读一轮，交接截图+任务+约束+方向句（不给源码/自辩/旧分）；采纳三秒测试、480px 缩略、遮标题盲看、首条“重做”、保留行、减法、按影响顺序、防死循环；输出锚定 DESIGN.md + nsh-design-guides 三组清单，以“阻断/改进/保留/未验证 + 逐组通过/需修”收口，不强制数字打分；无隔离子 Agent 时自查并写“未独立评审”，无实际画面写“未验证实际视觉” |
| 23 | 只读评审 `task-review.md`：只交证据、诊断与建议，不改产品文件、不生成新方向、不进入修正循环 | 采纳 | 写入本 skill「何时使用」表与评审协议 |
| 24 | 交付前减法：逐条点名填缝文字、无信息小字、多层面板/数据/装饰，删完主角要更强（`reviewer-manual.md`、`SKILL.md`） | 采纳并落地 | 写入审计第 4 步；本仓已把“禁空闲 `Notice::info("暂无…")`、去复读副标题、唯一状态条、每屏单焦点、卡片不套卡片”变成规则/门禁案例（`c7d122f`、`check-static.ps1`） |
| 25 | 说出口的结果要核实：写“已保存”就重开看原值；导出/发送查产物；失败标在原处且保留输入可重试；编辑已有对象验证打开值一致（`light-path.md`、`tasks`） | 采纳 | 写入审计第 5 步与本仓交互测试/隔离启动验证；呼应 DESIGN.md §06 五态（部分成功/降级保留已成功数据、错误给下一步）与“不伪造成功/零值/占位” |
| 26 | 过程工作区 `.oil-ui/<任务>` 隔离、交付前核对 `git diff/status` 不把过程文件带进提交、不引用 `.oil-ui`（`workdir.md`） | 改写 | 沿用本仓既有被 `.gitignore` 忽略的 `.scratch/ui-review/`（`#187` 验收同款）；截图/候选/临时导出不提交，正式测试/文档/资产放仓内正式位置，交付前清理临时文件；不另造目录管理脚本 |
| 27 | 版本检查 `check_update.sh/py`、`oiloil-image.mjs preflight`、生图/素材 `curate-media.mjs`/`prep-image.mjs`、视频/录屏、oiloil 在线服务、推荐安装 `oil-tone`/Pro/CLI（`SKILL.md`、`tools.md`、`media.md`） | 舍弃 | 本 skill 自包含、离线、零第三方脚本与网络检查；不安装外部 skill、不调用生图/素材抓取/付费服务；`assets` 与依赖只来自本仓正式资产与既有工具链 |
| 28 | 小游戏/强手感操控、实时 3D、成套生图素材、视频叙事（`play.md`、`media.md`） | 舍弃 | Genshin-Go 是数据管理桌面工具，无此类界面；不引入图像生成或 3D 依赖 |
| 29 | 图片处理/DESIGN.md 规范治理/存量老项目多轮精修与单组件极致打磨（`README` 中 Pro 定位） | 部分采纳 | 本 skill 处理“发现规范冲突先上报、不擅自合并”和“单组件也走方向卡+截图审计”；完整合并/改写 DESIGN.md 属维护者任务，不由 skill 自动执行；不引入 Pro 或额外风格库 |
| 30 | 回复最后列“接下来可以做”编号菜单与“回复编号”（`SKILL.md`） | 舍弃 | 本仓由 issue 流程与协作消息驱动，交付报告固定五件事即可；不附加交互式菜单噪音 |
| 31 | `oil-ux` 配套：先定义终点那一刻、看清原路、只留必要决定、内容多时留手边上下文、确认在后果前、中断恢复、部分成功如实标注（`skills/oil-ux/SKILL.md`） | 吸收为规范核对，不另设 skill | 这些原则已落在 DESIGN.md §06（五态、高危/不可逆合同、输入稳定挂载、玩家文案）与现有键盘/弹窗/档案测试中；本 skill 只在方向卡第 1–2 行与五态清单强调“用户办成什么”，不复制第二套流程规范 |
| 32 | `oil-motion-effect` 配套：CSS 原生曲线优先、弹簧 `spring.mjs`、6 条 CSS/JS 避坑配方、`motion_check.mjs` 实机逐帧检查（`skills/oil-motion-effect/SKILL.md`） | 舍弃工具/大部分规则，仅核对工程底线 | NSH 是 Rust 自绘非 CSS 实现，不引入其脚本或弹簧参数；其中“reduced-motion 不一刀切抹平、弹层离场可打断不靠裸 timer、焦点归还+Esc、侧栏收放不挤压内容”与本仓 `reduce_motion()`、`ConfirmDialog` 焦点归还、`AppShell` 单次 `LayoutAnimation.configureNext` 及测试一致，改动相关动效时按 nsh-design-guides 与 motion-gate 核对 |
| 33 | 参考作品的许可与来源标注：写明参考版本、许可与“只借鉴规则/重写”边界（`LICENSE`） | 采纳为约束 | 记录于本文件与 SKILL.md frontmatter `metadata.research_source`；本仓库不包含 oil-ui 的任何文件副本，后续如直接复用须补 MIT 声明与来源 |
