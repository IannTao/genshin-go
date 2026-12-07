# `.agents/skills/ui-review/SKILL.md` 独立评审报告

- **评审对象**：`.agents/skills/ui-review/SKILL.md`（提交 `65f61e2`，共 269 行）
- **参照基线**：`DESIGN.md`（`5ea9c75`）、`docs/design/fig-vs-app-style-gaps.md`（`e151ad8`）、`docs/design/skill-fit-review.md`（`8df9bef`）、`.agents/skills/nsh-design-guides/`（1,736 行）、`.agents/skills/nsh/SKILL.md`、`crates/workbench/src/`（`65f61e2`）
- **约束声明**：本报告仅做独立评审，不修改 `.agents/skills/ui-review/SKILL.md`，不合并进 `main`。

---

## 一、六维评审结论总览

| 维度 | 结论 | 核心依据 |
|---|---|---|
| 1. **完整性** | **基本完整，缺少 2 块建议项** | 精确修正动词（8 个）、P0–P3 分级、Refactoring UI 无 CSS 6 法则、三层令牌与 `theme()` 收敛、四段状态闭环 + 6 条业务流程均已覆盖；**缺漏** `skill-fit-review.md` 明确推荐的「认知负荷检查项（工作记忆 ≤4 / 单一焦点 / 渐进披露）」以及「明文禁止浏览器脚本 + NSH `nsh run` 截图 vs `Headless` 行为测试边界」声明。 |
| 2. **冲突与重复** | **存在 3 类实质冲突 + 轻度重复** | ① 与 `DESIGN.md` 冲突：漏掉正文色 `Charcoal #4d4d4d`、`24px`/`16px 500` 不在 8 档字号规范内、`ACCENT` 主操作/状态语义混用、`TABLE_HEADER` 从旧 `.fig` 取值会直接撞上 P0 色板门禁；② 与 `nsh-design-guides` 冲突：声明 `nsh-design-guides > 本 Skill` 却无覆盖条款，导致本 Skill 禁用 `theme()` 与 `nsh-design-guides` 推荐 `theme()` 直接打架，且整张 Finishing checklist（Motion inventory、gallery 页、自绘标题栏、同心圆角）在本仓库当前不可通过；③ 重复：间距法则与 `nsh-design-guides` 高度重复，Skill 内部对 4 条规则重复 4–8 次。 |
| 3. **可执行性** | **框架清晰，但 10 余处判定缺乏机械口径** | `critique` / `polish` / 状态闭环与报告模板落地性好；但纯黑检索漏掉 `black()`/`rgb(0)`、圆角检测漏 `.rounded_lg()` 且误伤 `Switch`、未定义「最小窗口」像素值、`selectable_button` 只改选中分支会制造对比度退化、Windows 中文下 `500` 字重不可靠、`theme()` 收敛表含不存在的 `theme().border` 而漏掉 35 处的 `preset_editor.rs` 统计与非响应式闭包坑。 |
| 4. **误带 Web/CSS** | **表现良好，仅 2 处轻微残留** | 未引入 `clamp()`、CSS 变量、`box-shadow` 阶梯、`@font-face`、Tailwind 类名或 Playwright 脚本；仅 L88 沿用 CSS 写法 `#000000`（Rust 中为 `black()` / `rgb(0)`），L48/L54/L135 沿用数字字重 `400/500` 而非 `FontWeight::*` 且忽略 Windows 微软雅黑缺少 `500` 的限制。 |
| 5. **格式与规范** | **整体规范，链接全部有效** | YAML frontmatter 与仓库内 `nsh` / `nsh-design-guides` 风格一致，Markdown 相对路径与 `#anchor` 全部有效，`65f61e2` 引用的源码行号全部核对准确；小问题：`description` 漏提「写 UI spec / 拆票」触发场景，正文硬编码了多处易腐化行号且路径前缀不统一。 |
| 6. **真实场景走查** | **1/3 可直接落地，2/3 会卡壳或退化** | 实测 `fig-vs-app-style-gaps.md` 三条典型差距：「输入框去 `theme()`」可直接落地；「同页两个 24px 标题」在页头字号与 Windows `500` 字重上撞规范；「选中态实心主色抢权重」照抄改法会导致选中 `#e1efea` 与未选 `#e0e8da` 几乎无对比度；「表头 `theme()`」触发 `DESIGN.md` vs 旧 `.fig` 死锁。 |

---

## 二、按严重度分级的问题清单

- **统计**：**P0（必须改）4 条** ｜ **P1（应该改）4 条** ｜ **P2（可选）3 条**（合计 11 条）

### P0 — 必须改（会导致规则死锁、门禁失效或引入真实 UI 退化）

#### P0-1：`DESIGN.md`（目标黑白纸规范）与旧 `.fig`（绿灰设计稿）及现行常量混用，在 `TABLE_HEADER` 与 `ACCENT` 上形成规则死锁

- **位置**：
  - L89：`新增颜色不在 DESIGN.md 第 01 节色板内，或新增 AdaptiveColor 没有成对的浅/深值。`
  - L91：`判定：临时把 ACCENT 换成 INK，页面若只是变灰而没有信息损失，说明原用法是装饰。`（同见 L129–130）
  - L147：`主操作只用一种近黑实心（白字）` vs L187：`roster/detail/preset_editor.rs 的 theme().accent | 选中/强调 | ACCENT（主操作）或 NAV_ACTIVE_BG + INK（选中 tint）`
  - L185：`wishes/ui.rs:1683 | 表头底 | 新增 TABLE_HEADER 语义 token（目标值从设计稿取），不要直接拿 SURFACE 顶替`
- **问题**：
  1. **表头与深色/语义色触发 P0 死锁**：`DESIGN.md` 第 01 节只有浅色 12 色，没有深色主题值、没有业务语义色、也没有 `TABLE_HEADER`。L185 叫 worker 从“设计稿”取 `TABLE_HEADER` 目标值——而旧 `.fig`（`fig-vs-app-style-gaps.md` B8）的表头底是 `#EFF5F2` / `#1E2D3A`，一旦写入就会立刻违反 L89（不在 `DESIGN.md` 第 01 节色板内 → P0）。
  2. **`ACCENT` 角色自相矛盾**：现行代码（`launcher.rs:459`）里 `ACCENT` 是墨绿 `#215b49`，而在 `DESIGN.md` 第 07 节（L235）里 `ACCENT` 已被拆成两个目标角色——**主操作按钮 → `Obsidian #171717`（与 `INK` 同色）**、**确认/状态强调 → `Terminal Green #297a3a`**。Skill 一方面在 L147 说主操作是近黑实心，一方面在 L187 仍把 `ACCENT` 标注为“主操作”；更关键的是，若已迁到 `DESIGN.md`，主操作本身就是 `INK`，L91/L130“把 `ACCENT` 临时换成 `INK`”的判定会退化成空操作。
- **建议改法**（可直接替换对应条目）：
  - 在「边界与分工」增加一条基线区分：
    > - `docs/genshin-go.fig` 与 [docs/design/fig-vs-app-style-gaps.md](../../../docs/design/fig-vs-app-style-gaps.md) 只作为**页面信息骨架与现状差距索引**；涉及颜色、圆角、字号与描边时一律以 [DESIGN.md](../../../DESIGN.md) 为准，不得从旧 `.fig` 抄入绿灰/薄荷色值。
  - L89 改为：
    > - [ ] **色板漂移**：浅色新增颜色不在 [DESIGN.md](../../../DESIGN.md) 第 01 节色板内，或深色分支/业务语义色（危险、风险、星级）未登记在主题常量区（`crates/workbench/src/launcher.rs` 常量区或后续 `ui::tokens`）且未经浅/深双色成对定义。判定：页面与组件装配代码中出现裸 `AdaptiveColor::rgb(...)` 即 P0；新增 `AdaptiveColor::rgb(light, dark)` 无业务理由填同值即 P0。
  - L91 / L130 / L187 拆清主操作与强调色：
    > - L91 判定改为：`临时把所有彩色（Terminal Green、语义色及存量绿 ACCENT）降为 INK / MUTED_INK，若页面无状态或信息损失，说明原用法是装饰。`
    > - L185 改为：`新增 TABLE_HEADER 语义 token：浅色在 DESIGN.md 中性阶内取值（如 Paper White #fafafa 配 1px #ebebeb 底边线），深色同步补成对暗色中性值并登记到 DESIGN.md 第 07 节，禁止抄入旧 .fig 的 #EFF5F2。`
    > - L187 改为：`主操作迁至主按钮组件（目标近黑 Obsidian #171717 白字，存量过渡期走统一主按钮 helper，不再直接写 ACCENT）；选中态迁至选中 tint 组合（见「选中态」规则）。`

---

#### P0-2：优先级声明（`nsh-design-guides > 本 Skill`）与本 Skill 的 `theme()` 禁令、Finishing checklist 门禁正面冲突

- **位置**：
  - L10：`优先级固定为：DESIGN.md（长什么样）> nsh-design-guides（NSH 怎么写、状态与无障碍底线）> 本 Skill（怎么审、怎么改、怎么报）。三者冲突时按此顺序服从`
  - L25 / L92：`裸色值、AdaptiveColor 和 NSH 默认 theme() 都不应出现在页面装配代码里` / `本次新增或改动处…直接 .bg(theme().secondary) 即 P0`
  - L234 / L269：`已跑 nsh-design-guides 的 Finishing checklist 与 Accessibility checklist`
- **问题**：
  1. **优先级反噬本 Skill 自己的 P0 规则**：`nsh-design-guides`（L276、L318–322、L1644）明确要求 Rust 端通过 `theme()` 消费颜色、禁止在代码中写 `rgb()`；而本 Skill 禁止使用 NSH 默认 `theme()`，并把三层令牌建在 `AdaptiveColor::rgb(...)` 常量上（因为本仓库尚未覆写 NSH 默认主题文件）。若不显式声明“项目级覆盖”，按 L10 的优先级排序，`nsh-design-guides` 会直接推翻本 Skill 的 P0 `theme()` 禁令。
  2. **Finishing checklist 作为全量门禁当前不可通过**：`nsh-design-guides` 的 Finishing checklist 含四项与本仓库现状或 `DESIGN.md` 冲突的硬条款——① 要求每屏编写并实机验证 `Motion inventory`（L1692），而本仓库 `DESIGN.md` 未定义动效清单；② 要求存在覆盖所有变体/状态的 `ui` gallery 页（L1668）；③ 要求桌面端隐藏系统标题栏并自绘顶栏（L1706，与 `apps/desktop/src/main.rs` 现状不符）；④ 要求大容器圆角 > 控件圆角且嵌套同心 `inner ≈ outer − gap`（L1609–1611），与 `DESIGN.md` 固定 `6px`（`NO RADIUS > 6`）直接矛盾。不标注覆盖与豁免范围，worker 每次交付都会卡死在 L269 或被迫敷衍打勾。
- **建议改法**（在「边界与分工」末尾新增一节「本仓库对 `nsh-design-guides` 的显式覆盖」）：
  ```markdown
  ### 本仓库显式覆盖（优于通用 `nsh-design-guides` 默认项）

  1. **令牌承载方式**：在完成 NSH 主题文件覆写前，本仓库以 `crates/workbench/src/launcher.rs`（未来 `ui::tokens`）中的 `AdaptiveColor` 常量为唯一语义令牌源；覆盖 `nsh-design-guides` 中直接调用默认 `theme()` 的写法，禁止新增默认 `theme()` 颜色调用。
  2. **圆角体系**：遵循 `DESIGN.md` 固定 `2 / 6 / 9999` 规则，覆盖 `nsh-design-guides` 的「大容器圆角大于控件圆角 / 同心圆角推算」条款。
  3. **Finishing checklist 阶段性豁免**：交付门禁仅检查本次改动触及的页面与控件；以下三项为全仓架构债，在专项立项前在报告中记为「项目豁免」而非阻断单次 PR：自绘隐藏式标题栏、`ui` 全量组件 gallery 页、未涉及动效改造页面的 Motion inventory。
  ```

---

#### P0-3：文字明度档位与字号/字重规则与 `DESIGN.md` 冲突，且在 Windows 中文环境下会造成标题与正文“视觉无差”

- **位置**：
  - L24：`字号走 8 档，圆角只用 2/6/9999，文字明度只用 INK / MUTED_INK / 禁用三档。`
  - L48 / L241：`重复的同级标题降为 16px / 500 的区块标题，保留页头唯一标题`
  - L54 / L100 / L135：`标题用 INK + 500，正文用 INK 或 MUTED_INK + 400` / `是否存在 MUTED_INK 辅助层与 500 字重标题`
  - L97：`页头 24px 与内容里再出现 24px / BOLD 标题`
- **问题**：
  1. **遗漏 `DESIGN.md` 的正文层 `Charcoal #4d4d4d`**：`DESIGN.md`（L21、L50、L63、L189）规定文字明度为四档——标题 `Obsidian #171717`、正文 `Charcoal #4d4d4d`、辅助说明 `Stone #666666`、禁用 `Ash #c9c9c9`。本 Skill 压缩成 `INK / MUTED_INK / 禁用`，导致标题与正文被迫同用 `INK`。
  2. **Windows 默认中文字体下 `500` 字重几乎失效**：实查 `crates/workbench/src` 全仓零 `font_family` 声明（`fig-vs-app-style-gaps.md` A6），Windows 默认微软雅黑只有 `400/700`（`skill-fit-review.md` L19 已重点预警），且全仓现有代码零处使用 `FontWeight::MEDIUM`。当标题与正文同为 `INK`，仅靠 `500` 区分时，在未打包 `Noto Sans SC` 前标题与正文会渲染成几乎相同的黑字。
  3. **`24px` 与 `16px / 500` 不在 `DESIGN.md` 8 档字号表内**：`DESIGN.md` 8 档是 `64 / 56 / 30 / 16 / 14 / 13 / 12 / 11px`，不含 `24px`（`24px` 是 `sidebar.rs:127` 现状），且 `16px` 在 `DESIGN.md` 是 `body (400)` 而非 `500` 区块标题。L24 要求“字号走 8 档”而 L97/L241 又要求保留 `24px` 页头，worker 无所适从。
- **建议改法**：
  - L24 改为：
    > 4. **数值来自标尺。** 间距走 4px 网格，字号按 `DESIGN.md` 8 档收敛（桌面页头在 `DESIGN.md` 未补充桌面中间档前，保留 `launcher/sidebar.rs` 唯一页头作为存量过渡态，内容区不得再新增 8 档之外的字号），圆角只用 2/6/9999，文字明度遵循 `DESIGN.md` 阶梯（标题 `INK` `#171717` / 正文 `BODY_INK` `#4d4d4d`（未拆出前暂用 `INK`） / 辅助 `MUTED_INK` `#666666` / 禁用 `Ash` `#c9c9c9`）。
  - L48 / L54 / L100 / L135 统一补充 Windows 中文落地口径：
    > 区块标题统一为 `16px` + `INK`（Rust 写 `.text_size(px(16.0))`），正文 `14px` + `BODY_INK`（未拆出前用 `INK`），辅助 `13px` + `MUTED_INK`。在全仓引入 `Noto Sans SC` 前，Windows 微软雅黑缺少 `500` 字重，**禁止单靠 `FontWeight::MEDIUM` 拉开标题与正文**，必须同时叠加字号阶梯（`16px` vs `14px`）与明度差，或对小号区块标题使用 `FontWeight::SEMIBOLD`（仅限 ≤16px 桌面工作台标题，大标题仍严守 `DESIGN.md` `NO LIGHT / SEMIBOLD`）。

---

#### P0-4：`selectable_button` 选中态改法漏改未选中分支且未区分三类控件，照抄会造成严重对比度退化

- **位置**：
  - L48（`quieter`）：`选中态改为浅色 tint（NAV_ACTIVE_BG + INK，或新增同等语义的 selected token），去掉 BOLD`
  - L98（P1）：`判定：selectable_button 的选中分支；选中应是浅 tint + 主色/近黑文字。`
  - L147（法则 4）：`selectable_button 的选中分支应降为 tint。`
- **问题**：
  1. **只改选中分支会直接破坏可读性**：实查 `crates/workbench/src/launcher.rs:701-703`，`selectable_button` 的未选中分支是 `.bg(CONTROL)`（`#e0e8da` 灰绿实心）。如果 worker 照抄 L48，只把选中分支改成 `NAV_ACTIVE_BG`（`#e1efea` 浅绿）+ `INK` 且去掉 `BOLD`，那么**选中态 `#e1efea` 与未选态 `#e0e8da` 亮度几乎一致、文字同色同字重**，用户无法分辨当前选中项！
  2. **三处措辞不统一**：L48 写 `NAV_ACTIVE_BG + INK`（去 BOLD），L98 写 `主色/近黑文字`，`DESIGN.md` L237 写浅中性底（`#ffffff` + `#ebebeb` 描边）+ `Obsidian #171717`。
  3. **未区分三类不同语义控件**：`selectable_button` 在仓库中被混用于筛选 chip（`wishes/ui.rs`）、分类页签（`encyclopedia/ui.rs`）和分段控件（`launcher/settings.rs`、`profile.rs`）。按 `nsh-design-guides` L121，页签与分段控件应迁为语义组件或「轨道 + 选中滑块」结构，不能继续一刀切套用 `selectable_button`。
- **建议改法**（替换 L48 / L98 / L147 中选中态措辞）：
  > 改造 `selectable_button` 时必须**成对修改选中态与未选中态**：
  > - **筛选 chip / 轻页签**：未选中 = `CARD`（或透明）+ `1px BORDER` 描边 + `MUTED_INK`；选中 = 浅色 tint（`NAV_ACTIVE_BG`，目标视觉收敛后按 `DESIGN.md` L237 用高对比中性底 + `1px` 清晰描边）+ `INK`（可配 `FontWeight::MEDIUM`/`SEMIBOLD` 或状态色指示，不再填实心主色 + 白字）。
  > - **分段控件**（`launcher/settings.rs`、`profile.rs`、`inventory/ui.rs`）：属于「概念不匹配」，应拆出独立分段控件（浅色轨道 + `CARD` 白底带 `BORDER` 描边的选中段），不再复用 `selectable_button`。

---

### P1 — 应该改（关键能力缺漏、判定不可机械执行或与源码脱节）

#### P1-1：缺少 `skill-fit-review.md` 明确推荐的「认知负荷检查表」与「NSH 视觉验证方式声明」

- **位置**：L32–36（`critique`）、L229–235（改完自检）。
- **问题**：
  1. `docs/design/skill-fit-review.md`（L154、L162、L200）将 `impeccable` 的 **Operate 操作型应用准则** 与 **认知负荷 8 项检查表**（工作记忆 ≤4 项、单一焦点、分块、渐进披露）列为第一优先级核心内容；当前 Skill 仅保留了视觉层面的 P0–P3，没有信息架构与认知负荷维度的可判定条目。
  2. `skill-fit-review.md` L201 明确要求标注「禁止用浏览器脚本；视觉验证以运行窗口浅/深色截图 + `nsh-design-guides` Finishing checklist 为准」。当前 Skill 未声明 `Headless` 测试只验行为不验样式，也未明文禁止引入 Playwright/浏览器脚本。
- **建议改法**：
  - 在 `critique` 下补充 4 条可直接判定的认知负荷检查项：
    > - **认知负荷快检（Operate 模式）**：① 单屏主焦点/主操作 ≤ 1 个；② 同一表单或筛选组的并列选项超过 4 项时必须分块或折叠进菜单/次级区域；③ 页面只暴露当前任务决策所需信息，低频配置进设置页或菜单（渐进披露）；④ 不追求“炫技/入场仪式感”，熟悉、稳定、可扫读优先。
  - 在「改完自检」顶部补充验证方式声明：
    > **验证边界**：禁止使用 Playwright / 浏览器 DOM 脚本；`cargo test` 与 `nsh_testing::Headless` 只证明行为与 `test_id` 布局断言，**不替代视觉验收**。所有可见改动须通过 `nsh run` 实机窗口在浅/深双色下人工或截图核验；环境无法起窗时必须在交付报告「未验证」中显式列出。

---

#### P1-2：P0/P1/P2 多条机械判定规则漏检 Rust/NSH 写法或缺少可验证阈值

- **位置**：L88、L89、L90、L92、L93、L105/L227/L255/L265、L110、L111、L135、L215。
- **问题**：以下 10 处规则在 worker 真正落地时会漏检、误报或无法判定：
  1. **L88 纯黑检测**：仅写 `#000000` / `0x0000_0000`，漏掉 NSH Rust 的 `black()`、`rgb(0)`，且未豁免 `DIALOG_BACKDROP` 的半透明黑遮罩（`DESIGN.md` L238）。
  2. **L90 圆角检测**：仅查 `.rounded(px(n))` 且只豁免“导航胶囊”，漏掉 `.rounded_lg()`（8px）/ `.rounded_xl()`（12px），同时会误杀 `Switch`（`launcher.rs:657,679`）与进度条轨（`fig-vs-app-style-gaps.md` D3）合法使用的 `.rounded_full()`。
  3. **L92 `theme()` 检测**：仅写目测“深色下出现 `#404040`”，未给出确定性命令 `git grep -n "theme()" -- crates/workbench/src`。
  4. **L93 对比度**：只写“对比度不足”，未给 WCAG AA 门槛（正文 ≥ 4.5:1，大字与 UI 边界 ≥ 3:1）。
  5. **L105 / L227 / L255 / L265「最小窗口」**：`apps/desktop/src/main.rs` 并未配置 `min_size`，worker 不知道“最小窗口”具体测多大宽度。
  6. **L110 4px 网格检测**：写“`.px_*` / `.py_*` 出现非 4 倍数”不准确——NSH 的 `.px_1`..`.px_6` 本身就是 4px 步进，实际破网格的是 `.px(px(n))` / `.py(px(n))` / `.p(px(n))` / `.gap(px(n))` / `.h(px(n))` 字面量，且需豁免 `1px` 发丝边框与 `2px` 导航细件。
  7. **L111 / L135 等宽数字**：要求数字列用等宽字体，却未指明 NSH Rust 的实际 API（`.tabular_nums()`，见 `.agents/skills/nsh/references/rust.md:159`），也未说明全仓尚未声明 `font_mono`。
  8. **L135「一屏最多 3 个字号」**：桌面工作台常规页面（页头 + 区块标题 + 正文/按钮 + 副标题/等宽标签）天然是 4 档，`nsh-design-guides` L1617 也允许 3–4 个字号；写死 3 个会在几乎每页误报。
  9. **L215 状态闭环判定**：只说“看 `disabled`”，漏掉本仓库按钮常用的 `action_button_with(..., Some(enabled))`（`launcher.rs:599-605`）。
- **建议改法**（逐条替换）：
  - L88：`text_color` / `.bg` 使用 `black()`、`rgb(0)`、`0x0000_0000` 或 `#000000`（`DIALOG_BACKDROP` 半透明遮罩及 `▲`/单色图标除外）。判定：`git grep -nE "black\(\)|0x0000_0000|#000000"` 仅允许上述豁免项。
  - L90：`判定：矩形卡片、按钮、输入框与描边容器中出现 .rounded(px(n))（n > 6）或 .rounded_lg()/.rounded_xl()/.rounded_2xl() 即 P0；.rounded_full() 仅限导航胶囊、Switch 轨/滑块、圆形头像与细进度轨。`
  - L92：`判定：对本次改动文件执行 git grep -n "theme()"，不得新增任何 theme() 颜色调用；存量页面见「当前 theme() 怎么收敛」。`
  - L93：补足 `文字对比度满足 WCAG AA（正文 ≥ 4.5:1，大字与边框/控件边界 ≥ 3:1）`。
  - L105 / L227：明确窄窗验证口径为 `默认 1040×720 与窄窗基线 760×600（触发 launcher.rs 的 NARROW_CONTENT_WIDTH = 560px 断点）各看一次`。
  - L110：`判定：.p(px(n)) / .px(px(n)) / .py(px(n)) / .gap(px(n)) / .h(px(n)) 出现非 4 倍数（1px 发丝线与 2px 细件除外），或同规格按钮高度不一致。`
  - L111 / L135：注明 `数字列右对齐并调用 .tabular_nums()（如已配置等宽族则叠加 font_mono）；一屏最多 3–4 个字号、2 个字重`。
  - L215：`判定时优先看 .disabled(...) 或 action_button_with(..., Some(enabled)) 是否真正拦住再次触发，且禁用态有对应的 .disabled_style(...) 视觉反馈。`

---

#### P1-3：`theme()` 收敛表与语义色清单和当前源码事实存在偏差与遗漏

- **位置**：L103（P1 语义色跨页不一致）、L182–189（`theme()` 收敛表）。
- **问题**：
  1. 实查 `crates/workbench/src` 全部 61 处 `theme()` 调用：**全仓 0 处使用 `theme().border`**（L188 为空气条目）；而真正高频的 `roster/detail/preset_editor.rs`（35 处，占全仓 57%）、`encyclopedia/ui/detail.rs`（8 处）、`achievements/progress.rs`（4 处）在表中缺乏优先级标注，且后两处存在直接写 `.bg(theme().secondary)` 未包 `move ||` 闭包、导致深浅切换不响应的现网 bug。
  2. L103 遗漏了两处明显的裸语义色来源：`achievements/progress.rs:27-40`（13 个本地 `AdaptiveColor::rgb` 常量）和 `launcher/home.rs:69`（内联裸 `AdaptiveColor::rgb(0x00e5_ecdb, 0x0025_3b32)`）。
  3. L184 要求“输入组件内固定 `CARD` + `BORDER`”，但仓库尚无统一的输入框样式组件（`keyboard.rs` 仅有焦点注册函数 `register_input`），不说明落地载体容易让 worker 继续在页面里逐处手写。
- **建议改法**：
  - 删除 L188 空气条目 `theme().border`；在收敛表下方补充：
    > **已知高频清零清单与注意事项**：`roster/detail/preset_editor.rs`（35 处）、`encyclopedia/ui/detail.rs`（8 处）、`achievements/progress.rs`（4 处）为存量重灾区；后两者存在未包 `move ||` 闭包的非响应式 `theme()` 快照，统一替换为 `AdaptiveColor` 常量后可一并修复深浅切换不生效问题。输入框替换时优先在 `crates/workbench/src/launcher.rs`（或后续 `ui` 层）抽出共享 `text_input` 封装，再收口调用点。
  - L103 补入 `achievements/progress.rs` 与 `launcher/home.rs`。

---

#### P1-4：严重度分层错位与部分 P2 规则一刀切

- **位置**：L109（P2 页头结构不全）、L113（P2 图标不统一）、L118（P3 hover 微调）。
- **问题**：
  1. **L118 严重度偏低**：“按下/悬停改变尺寸导致邻居位移”会引发明显布局抖动甚至误点，违反 `nsh-design-guides` L1653，属于真实交互缺陷，不应归在“P3 锦上添花”。
  2. **L109 一刀切且字号偏差**：并非每个页面都需要右侧操作区或副标题（如插件管理/系统设置页，对照 `fig-vs-app-style-gaps.md` K2/L4）；且 `12px` 在 `DESIGN.md` 中是 `mono-sm`（等宽标签），Sans 副标题应固定 `13px`（`caption`）。
  3. **L113 图标尺寸口径过死**：只允许 `20/24` 会与 `nsh-design-guides` L829（按钮内图标应比 14px 文本小一档，即 `16px`）冲突；且现有 `launcher/icons.rs` 自身已混用 `stroke-width="1.8"`（L3–9）与 `stroke-width="2"`（L1, L11–29），值得顺手点明。
- **建议改法**：
  - 将“按下/悬停改变尺寸导致邻居位移”从 L118 移至 **P2**（若导致点击目标错位/遮挡则为 P0/P1），L118 仅保留“hover 洗色强度微调”。
  - L109 改为：`页头结构不全：有页面说明或页面级主操作的页面，缺 13px（MUTED_INK）副标题，或页面级操作散落在正文深处；无页面级操作的设置/展示页不强凑右侧按钮。`
  - L113 改为：`图标不统一：icon_svg 尺寸未落在 16（按钮/行内）/ 20（导航/工具栏）/ 24（大标识）三档，同一区域 stroke-width 不一致（注意 launcher/icons.rs 当前 1.8 与 2 混用），或用文字符号代替图标。`

---

### P2 — 可选（去重、防文档腐化与易用性打磨）

#### P2-1：与 `nsh-design-guides` 存在段落重复，且 Skill 内部 4 条核心规则重复 4–8 次

- **位置**：L138–142（间距法则 vs `nsh-design-guides` L361–393）；Skill 内部反复复述禁用 `theme()`（8 处）、圆角 ≤6px（7 处）、一屏一主操作（6 处）、跑 Finishing checklist（4 处）。
- **问题**：违背 L15「本页不重复」原则，后续改规则时容易改漏一处造成内部不一致。
- **建议改法**：L138–142 压缩为 3 行（只保留 `gap_1`→`gap_6` 速查与“不双倍 padding”，其余直接链接 `[Spatial grammar](../nsh-design-guides/references/design-guides.md#spatial-grammar)`）；Skill 内部以「P0–P3 分级验收」和「三层令牌」为唯一细则来源，其余章节改为简短引用。

#### P2-2：持久 Skill 中硬编码精确源码行号，且文件路径前缀不统一

- **位置**：L66（`launcher/icons.rs`）、L97（`sidebar.rs:127`、`accounts.rs:132`、`launcher/home.rs:897`）、L102（`settings.rs` 漏 `launcher/`）、L184–185（`profile.rs:168`、`encyclopedia/ui.rs:396`、`wishes/ui.rs:1683`）。
- **问题**：行号虽然在 `65f61e2` 上准确，但一改代码即过时；且同页混用全路径、相对 `crates/workbench/src/` 路径和裸文件名。
- **建议改法**：正文统一写相对 `crates/workbench/src/` 的规范路径 + 函数名（如 `launcher/sidebar.rs` 页头容器、`launcher/home.rs` 的 `management()`、`launcher/settings.rs`、`wishes/ui.rs` 的 `detail_header()`），精确行号仅保留在 L241–243 的示例块中。

#### P2-3：frontmatter 触发场景与若干微细节可补强

- **位置**：L3（`description`）、L72（`harden`）、L154（法则 5 判定）、L234/L269（锚点链接）。
- **问题**：① L3 未覆盖「写 UI spec / 拆 UI Issue」触发场景（正文 L219–227 有该节）；② L72“列表用虚拟化”未写 NSH Rust 具体 API `virtual_list`；③ L154“删掉一层卡片后信息关系仍成立”偏主观；④ L234/L269 链接未直达 `#finishing-checklist`。
- **建议改法**：
  - L3 开头补充 `用于编写 UI spec/拆票、按 spec 修改 crates/workbench 界面后做交付前自检…`；
  - L72 改为 `可增长列表（如 1000+ 抽卡记录）用 virtual_list，有界小列表用 Scroll + Each`；
  - L154 补充硬判据 `页面不存在 CARD 套 CARD 的二层嵌套，也不为单行纯文本套独立卡片`；
  - L234/L269 链接加上 `#finishing-checklist`；待本 Skill 合并进 `main` 时，同步在 `AGENTS.md`「规范与工作流指针」增加入口指针。

---

## 三、真实使用场景走查（取自 `docs/design/fig-vs-app-style-gaps.md`）

为验证本 Skill 能否产出**直接可执行的改法**而非复述原则，按现行 Skill 原文逐条走查 3 个真实差距：

### 场景 1：同页两个 24px 标题（差距 D2 游戏管理 / E1 米游社）

- **现状**：`launcher/sidebar.rs:127` 页头为 `24px Bold`；内容区 `launcher/home.rs:897`（“游戏目录”）和 `accounts.rs:132`（“米哈游账号”）又各写了一个 `24px Bold`。
- **按 Skill 走查**：能准确命中动词 `quieter`（L47）和 P1（L97），并给出具体指令“降为 `16px / 500` 区块标题，保留页头唯一标题”（L48、L241）。
- **落地卡点**：
  1. 保留的页头 `24px Bold` 既不在 `DESIGN.md` 8 档字号（`64/56/30/16/14/13/12/11`）内，也违反 `NO LIGHT / SEMIBOLD`（禁 Bold）与本 Skill L24“字号走 8 档”——worker 无法判断是维持 `24px` 还是改为 `30px`；
  2. 内容区改为 `.text_size(px(16.0)).font_weight(FontWeight::MEDIUM)` 后，因 Windows 微软雅黑缺少 `500` 且正文也用 `INK`，区块标题与下方正文区分度不足，且未提醒补 `role(AccessibilityRole::Heading)`。
- **走查结论**：**半可执行**——方向明确，但字号基线与 Windows 中文字重两处会卡住实现。对应上述 **P0-3**。

### 场景 2：选中态实心主色抢权重（差距 B3/B4/F3/G3/J1/L3，`launcher.rs:689-704`）

- **现状**：`selectable_button` 选中用 `ACCENT`（`#215b49`）+ 白字 + `BOLD`，未选中用 `CONTROL`（`#e0e8da`）+ `INK`，被祈愿筛选 chip、资料库页签、设置/角色分段控件共用。
- **按 Skill 走查**：能准确命中 `quieter`（L47）、P1（L98）和法则 4（L147），给出改法“选中态改为 `NAV_ACTIVE_BG + INK`，去掉 `BOLD`”。
- **落地卡点**：
  1. 只改选中分支时，选中态 `#e1efea` 与未选中态 `CONTROL #e0e8da` 明度几乎相同、文字同为 `INK` 且无字重差，**照抄即引入“看不出谁被选中”的严重退化**；
  2. L48、L98 与 `DESIGN.md` L237 三处对选中态文字/底色说法不一致；
  3. 没有指导把设置页/角色页的分段控件从 `selectable_button` 中拆出来。
- **走查结论**：**不可直接照抄（存在退化风险）**。对应上述 **P0-4**。

### 场景 3：`theme()` 中性灰块（差距 B0/B7/B8，`wishes/ui.rs:1571,1683`、`profile.rs:168`、`encyclopedia/ui.rs:396`、`preset_editor.rs`）

- **现状**：`crates/workbench/src` 共 61 处调用 NSH 默认 `theme()`，深色下出现 `#404040` 中性灰输入框与表头。
- **按 Skill 走查**：能准确命中 P0（L92）与「当前 `theme()` 怎么收敛」映射表（L182–191）。
- **落地卡点**：
  1. **输入框**（`profile.rs:168`、`wishes/ui.rs:1571`、`encyclopedia/ui.rs:396`）→ `CARD + BORDER`：**具体可执行**（只需明确先抽共享输入封装）；
  2. **表头**（`wishes/ui.rs:1683`）→ “新增 `TABLE_HEADER`（目标值从设计稿取）”：**触发死锁**——`DESIGN.md` 无表头色，旧 `.fig` 的 `#EFF5F2` 又违反 P0 L89；
  3. **`preset_editor.rs` 的 `theme().accent`** → 表中指向 `ACCENT（主操作）`，与 `DESIGN.md` 主操作近黑冲突；且 `detail.rs`/`progress.rs` 里的非响应式 `theme()` 快照未被指出。
- **走查结论**：**输入框可直接落地，表头与 `theme().accent` 会触发规则冲突**。对应上述 **P0-1、P0-2、P1-3**。

---

## 四、总评

**小改后发布**

这份 Skill 的整体架构、边界意识与去 Web/CSS 洁净度都很出色（269 行零外部依赖、动词表与 P0–P3 骨架贴合项目痛点、链接与源码核对扎实），不需要重写；但上线前必须先解开上述 **4 条 P0 规则冲突**（`DESIGN.md` vs 旧 `.fig` 死锁、`nsh-design-guides` 覆盖声明、文字明度/字号与 Windows `500` 字重、`selectable_button` 成对修改），并补齐 **P1 的认知负荷快检与机械判定口径**，即可正式发布给多 worker 使用。
