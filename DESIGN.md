# Genshin-Go 设计规范（DESIGN.md）

页面与交互状态以设计稿 [docs/genshin-go.fig](docs/genshin-go.fig) 为权威；本文件记录设计稿之外的跨页面约定。

> 本文档是 Genshin-Go 的**目标视觉与排版规范**，逐条转录自参考图（`Vercel · DESIGN.md`，Style Reference · Light，来源：Refero Styles `styles.refero.design/style/f24daf3a-d43f-4dec-85a9-8ac1d5148a03`，2026-12-03 抓取）并补充本项目桌面端的落地映射原则。
> 当前应用与旧设计稿的现状差异对照清单已随 6e4ab9d 移除；本文档只定义目标规范。

## 基准参数

白纸上排版的终端（*Typeset terminal on white paper.*）：近乎纯黑白，`#fafafa` 纸白底、`#171717` 近黑字、`1px` 发丝边框，除终端绿外不引入装饰色；大标题轻而紧，标签一律等宽大写，常规圆角固定 `6px`，层级靠发丝圈而不是投影。

| 参数 | 目标值 | 说明 |
|---|---|---|
| `THEME` | `light` | 本规范基线为浅色主题；深色主题色值**图中未给出**（见第 7 节落地约定） |
| `DENSITY` | `compact` | 紧凑信息密度 |
| `GRID` | `4px` | 间距与尺寸按 `4px` 网格步进 |
| `MAX-WIDTH` | `1280px` | 内容区最大宽度 |

---

## 01 色彩（Color Palette）

共 **11 个中性色 + 1 个终端绿**，外加 2 条限定用途的渐变色带。文字颜色只在 `#171717`、`#4d4d4d`、`#666666` 三档内变化；纯黑 `#000000` 仅限 `▲` 与图标使用。

### 实色表（12 色）

| Token 名称 | Hex | 角色与用途 |
|---|---|---|
| Paper White | `#fafafa` | 页面底色、浅色按钮 |
| Pure White | `#ffffff` | 浮起的卡片、输入框 |
| Hairline | `#ebebeb` | `1px` 描边，放大才看见 |
| Ash | `#c9c9c9` | 禁用文字、logo 水印 |
| Smoke | `#a8a8a8` | 三级文字、占位符 |
| Graphite | `#8f8f8f` | 页脚小字、次要信息 |
| Slate | `#7d7d7d` | 客户 logo 的灰 |
| Stone | `#666666` | 说明文字、辅助标签 |
| Charcoal | `#4d4d4d` | 正文、卡片描述 |
| Obsidian | `#171717` | 标题、深色按钮（不用纯黑） |
| Carbon | `#000000` | 只给 `▲` 和图标 |
| Terminal Green | `#297a3a` | 链接、标签、`✓` 确认 |

### 渐变色带（限定场景）

| 名称 | 色值（Stops） | 允许场景 |
|---|---|---|
| Spectrum Gradient | `#00ff95 → #ffd000 → #ff1744 → #9500ff → #00e5ff` | 营销首屏唯一允许的彩色 |
| Solar Edge | `#ffdc30 → #38a2ff` | 功能卡片的黄蓝两段渐变 |

### 界面配色组合示例（参考图原文）

- 页面底色用 `Paper White #fafafa`，卡片用 `Pure White #ffffff`，描边用发丝圈。
- 文字层级：标题 `Obsidian #171717` → 正文 `Charcoal #4d4d4d` → 说明 `Stone #666666` → 禁用 `Ash #c9c9c9`。
- 主操作实心按钮用 `Obsidian #171717`（白字 `#ffffff`）；命令行前缀 `▲` 用 `Carbon #000000`；确认行 `✓` 用 `Terminal Green #297a3a`。

### 参考图未给出的色彩项

- **深色主题（Dark Theme）色板**：图中未给出。落地时沿用 `crates/workbench/src/launcher.rs` 现有 `AdaptiveColor` 深色分支（其深色对照表已随 6e4ab9d 移除，后续统一以现有实现为准）。
- **错误 / 警告 / 信息及游戏星级语义色**：图中未给出（图中仅含确认绿 `Terminal Green #297a3a`）。项目业务必需的危险/风险/星级语义色暂沿用本项目已有 token（`crates/workbench/src/plugins.rs` 的 `RISK_BG #fef7ec` / `RISK_BORDER #e9c992`、`playtime.rs` / `plugins.rs` 危险色、`wishes/ui.rs` 与 `encyclopedia/ui.rs` 星级色），不得在非业务语义处新增装饰彩色。
- **Hover / Focus 态精确色值**：图中未给出。交互态维持 `crates/workbench/src/launcher.rs` 既有 hover / focus ring 机制，并在纯黑白纸基调下使用中性浅灰微抬而非高饱和染色。

---

## 02 字体与字号（Typography）

系统只允许 **2 个字体族、8 个字号**。核心分工：**Geist Sans 负责阅读，Geist Mono 负责盖章**（*Sans reads. Mono stamps.*）。文字颜色只在 `#171717` / `#4d4d4d` / `#666666` 之间按明度阶梯变化，不施加彩色着色。

### 字体族

| 角色 | 主字体 | 允许字重 | 替代 / 回退字体 | 用途与规则 |
|---|---|---|---|---|
| Primary | `Geist Sans` | `400` / `450` / `500` | `Inter`；中文回退 `Noto Sans SC (OFL)`（注记自参考图底栏） | 界面正文与大标题；字重 `400` 到 `450` 是签名选择 |
| Secondary | `Geist Mono` | `400` / `500` / `600` | `JetBrains Mono` | 标签、元数据、CLI 输出；一律大写，字距 `0.071em` |

> 中文排版特别约束（参考图原文）：英文大标题保留规范中的负字距；**中文标注与中文标题不加负字距**。

### 字号阶梯（8 档）

参考图字号表明确列出前 6 档；其余 2 档（`14px` 正文/控件与 `12px` CLI/标签）来自图中的排版演示、按钮/导航规格与 AI 规则，合计 8 个字号：

| 层级 | 字体族 | 字号 | 行高 | 字距（letter-spacing） | 字重 | 典型用途 |
|---|---|---|---|---|---|---|
| `display` | Geist Sans | `64px` | `1.0` | `-3.84px`（`-0.06em`） | `400` | 展示级超大标题 |
| `heading-lg` | Geist Sans | `56px` | `1.0` | `-3.36px`（`-0.06em`） | `450` | 首屏主标题（单行紧凑） |
| `heading` | Geist Sans | `30px` | `1.1` | `-1.5px`（`-0.05em`） | `400` | 区块/卡片主标题 |
| `body` | Geist Sans | `16px` | `1.5` | 图中未给出（默认 `0`） | `400` | 常规正文、Text Link |
| `body-sm`（图中未单独命名） | Geist Sans | `14px` | 图中未给出（建议同 `body` 取 `1.5`，控件内取单行居中） | 图中未给出（默认 `0`） | `400`（词标 `500`） | 紧凑正文、按钮、导航项（`14px / 400`）、导航词标（`14px / 500`） |
| `caption` | Geist Sans | `13px` | `1.54` | 图中未给出（默认 `0`） | `400` | 辅助说明、时间戳（`#666666`） |
| `mono-sm`（图中未单独命名） | Geist Mono | `12px` | 图中未给出（建议 `1.5`，与 `eyebrow` 一致） | `0.071em`（标签大写时） | 图中未给出（Mono 可选 `400/500/600`，建议常规 `400`） | CLI 面板文本、等宽标签与元数据 |
| `eyebrow` | Geist Mono | `11px` | `1.5` | `0.071em` | 图中未给出（建议 `400` 或 `500`） | 全大写眉标、微标签、元数据 |

> 说明：`display-1 / display-2 / small` 等命名在参考图中未出现；如桌面端需要介于 `16px` 与 `30px` 之间的页面标题，优先评估复用 `heading`（或按桌面端窗口密度在 8 档内收敛，不随意新增中间字号）。

---

## 03 圆角、表面与层级（Radius, Surfaces & Elevation）

### 圆角标尺

参考图只给出 **3 档圆角**（未给出 `0 / 4 / 8 / 10 / 12` 等多级标尺，且规则明确限制卡片与矩形按钮不得大于 `6px`）：

| 类别 | 圆角值 | 允许范围与约束 |
|---|---|---|
| `NAV`（细件） | `2px` | 细件、导航条局部元素可用 `2px` |
| `CARDS · BUTTONS`（标准容器） | `6px` | 卡片、矩形按钮、描边容器圆角固定 `6px`，**不能再大** |
| `PILLS`（胶囊） | `9999px` | **只给导航里的紧凑动作**，不给普通卡片 |

### 三层表面（Surfaces）

| 层级 | 名称 | 色值 | 语义说明 |
|---|---|---|---|
| `LEVEL 0` | Page Canvas | `#fafafa` | 默认页底，偏暖的纸白 |
| `LEVEL 1` | Card Surface | `#ffffff` | 比页底亮一档，靠双层发丝圈抬起 |
| `LEVEL 2` | Inverted Surface | `#171717` | 偶尔反转，用来在浅色网格里做局部点缀 |

### 高度与发丝圈（Elevation & Hairline Rings）

> 核心原则：**不用投影表示高度**。“在表面之上”只意味着“有描边”，整体像印刷品一样平。

| 表面 / 控件类型 | 描边 / 发丝圈定义 | 阴影规则 |
|---|---|---|
| `Bordered Card` | `0 0 0 1px rgba(0, 0, 0, .08), 0 0 0 2px #fafafa`（双层发丝圈，在任何背景上均成立） | 禁止 `drop-shadow` |
| `Ghost Button / Link` | `0 0 0 1px #ebebeb`（单层 `#ebebeb` 发丝圈） | 禁止 `drop-shadow` |
| 弹窗 / 浮层（Modal / Popover） | **图中未给出**（图内未包含弹窗或下拉浮层样例） | 本项目无投影层级需求；模态浮层沿用 `crates/workbench/src/launcher.rs` 的 `DIALOG_BACKDROP` 遮罩 + `1px` 发丝描边区分层级，不加模糊重投影 |

---

## 04 关键组件（Components）

### 1. 导航栏与首屏结构（Navigation & Hero）

- **导航栏**：高度 `64px`，背景 `#fafafa` 叠加 `blur(20px)`，**无底部分割线**。
- **导航左侧**：`▲` + 词标（`14px / 500`），导航项（`14px / 400`），项间距 `24px`。
- **导航右侧**：描边按钮（Ghost Outline）+ 胶囊主按钮（Pill）。
- **首屏主标题**：`heading-lg`（`56px` / 字重 `450` / 字距 `-3.36px` / 行高 `1.0`）。
- **首屏图标剪影**：`▲` 为 `Carbon #000000`、`1:1` 比例、无边框、无背景图。

### 2. 按钮（Buttons · 四种）

| 变体 | 背景 | 文字颜色 | 描边 | 圆角 | 内边距 | 字体 | 适用范围 |
|---|---|---|---|---|---|---|---|
| `Filled Black` | `#171717` | `#ffffff` | 无 | `6px` | `12px 20px` | Geist Sans `14px / 400` | 主操作按钮 |
| `Ghost Outline` | 透明 | `#4d4d4d` | `0 0 0 1px #ebebeb` | `6px` | 四周 `20px` | Geist Sans `14px / 400` | 次操作按钮 |
| `Pill` | 示意为 `#171717`（或透明描边） | 示意为 `#ffffff`（或 `#4d4d4d`） | 描边态用 `#ebebeb` | `9999px` | 横向 `12px`（纵向图中未给出，建议随导航紧凑高度取 `6px–8px`） | Geist Sans `14px / 400` | **只用于导航按钮** |
| `Text Link` | 无 | `#171717` 或 `#4d4d4d` | 无（示意带下划线） | `0` | 无 | Geist Sans `14–16px` | 行内文字链接 |

> **图中未给出**：按钮禁用态背景与描边数值（仅在色板演示标注禁用文字使用 `Ash #c9c9c9`）、图文组合按钮的图标尺寸与图文间距（本项目图标沿用 `crates/workbench/src/launcher.rs` 的 `20×20` 与 `4px` 网格间距，建议图文间距 `8px`）。

### 3. 卡片与 CLI 面板（Cards & CLI Panel）

| 变体 | 背景 | 描边 | 圆角 | 内边距 | 排版与特殊元素 |
|---|---|---|---|---|---|
| `Bordered Card` | `#ffffff` | 双层发丝圈 `0 0 0 1px rgba(0,0,0,.08), 0 0 0 2px #fafafa` | `6px` | `16px` | 标题 `#171717`，正文 `#4d4d4d`，说明 `#666666` |
| `Inverted Card` | `#171717` | 无（靠深浅反转区分） | `6px` | 图中未单标（建议同 `16px`） | 极少使用，仅在浅色网格中做局部点缀；浅色文字配 Mono 大写元数据 |
| `CLI Panel` | `#ffffff` | `1px #ebebeb` | `6px` | 图中未单标（建议 `12px–16px`） | `Geist Mono 12px`；命令前缀 `▲`（`#000000`），确认行 `✓` 用 `#297a3a` |

### 4. 输入框与徽章（Inputs & Badges）

- **输入框（Input）**：**图中未给出**独立组件尺寸与内边距。仅明确背景用 `Pure White #ffffff`、占位符文字用 `Smoke #a8a8a8`；按本规范其余规则推演，描边应为 `1px #ebebeb`、圆角 `6px`、输入正文 `14px` `#171717`（高度按本项目桌面端需求取 `4px` 网格倍数，如 `32px / 36px`）。
- **徽章（Badge）**：**图中未给出**独立徽章盒模型数值。仅明确标签文字遵循 `MONO EYEBROW`（`Geist Mono 11–12px` 大写、字距 `0.071em`）及确认标签可使用 `Terminal Green #297a3a`；若需要容器描边，沿用 `1px #ebebeb` 与 `6px`（或导航/状态紧凑胶囊 `9999px`）。

---

## 05 给 AI 的核心规则（Rules for Agents）

> 本节保留参考图英文规则名与中文解读，并转为本仓库 Agent 在编写或审查 UI 时的**可验证检查条目**。

### Agent 速查色板（Quick Color Reference）

| 角色 | Hex |
|---|---|
| `Background` | `#fafafa` |
| `Text` | `#171717` |
| `Border` | `#ebebeb` |
| `Accent ▲ only` | `#000000` |
| `Primary action` | `#171717` |

### 必须遵守（✓ DO）

1. **`OBSIDIAN TEXT`**：所有主文字与实心主按钮填充使用 `#171717`，不得使用纯黑 `#000000`。
2. **`6PX RADIUS`**：卡片、矩形按钮、输入框与描边容器圆角一律为 `6px`（导航细件可为 `2px`）；`9999px` 仅用于导航栏胶囊按钮。
3. **`WEIGHT 400-450`**：`56–64px` 展示级大标题字重保持在 `400` 至 `450`，英文大标题字距设为 `-0.06em`（中文不加负字距）。
4. **`MONO EYEBROW`**：所有眉标、元数据、字段标签与状态代码使用 `Geist Mono`（回退 `JetBrains Mono`），`11–12px`、全大写、字距 `0.071em`。
5. **`HAIRLINE RING`**：卡片与描边控件使用发丝边框（Web/CSS 场景双层 `box-shadow: 0 0 0 1px rgba(0,0,0,.08), 0 0 0 2px #fafafa`；NSH 原生端见第 7 节降级规则），不使用 `drop-shadow`。
6. **`96-128 RHYTHM`**：落地页/长文级大区块间距取 `96–128px`，不通过切换大块背景色或加横贯分割线切分区域（桌面工作台内部仍按 `4px` 网格紧凑排布）。
7. **`▲ AND ✓`**：命令行/终端日志区块中，命令前缀使用纯黑 `▲`（`#000000`），完成/确认行使用 `Terminal Green #297a3a` 的 `✓`。

### 严格禁止（× DON'T）

1. **`0% COLORFULNESS`**：除 `Terminal Green #297a3a`、限定首屏/功能卡渐变以及业务必需语义色（见第 1、7 节）外，禁止引入任何装饰彩色。
2. **`NO RADIUS > 6`**：卡片与矩形按钮圆角严禁超过 `6px`（禁止随意使用 `8px / 10px / 12px`）。
3. **`INK SCALE ONLY`**：常规文字颜色严禁脱离 `#171717` / `#4d4d4d` / `#666666` 三档（禁用态 `#c9c9c9`、占位符 `#a8a8a8`、页脚 `#8f8f8f` 仅用于各自指定角色）。
4. **`NO DROP SHADOW`**：严禁用投影表达卡片/按钮高度；要么用发丝圈，要么保持纯平。
5. **`NO LIGHT / SEMIBOLD`**：大标题严禁使用 `300`（Light）或 `600–700`（SemiBold / Bold）字重。
6. **`TIGHT LEADING`**：`56–64px` 大标题行高严禁超过 `1.0`。
7. **`MONO OWNS LABELS`**：标签、元数据、代码与 CLI 输出严禁使用 `Geist Sans`。

### 两条总纲检查（自检清单）

- **`TYPOGRAPHIC DISCIPLINE`**：审查任意新增页面时，确认未引入第 3 个字体族、未超出 8 个字号、未对正文文字使用彩色。
- **`THE TRIANGLE PROTOCOL`**：全局检索 `#000000`，确认除 `▲` 与品牌/单色符号外，不存在任何 `#000000` 文本或容器背景。

---

## 06 品牌与符号规范（Brand & Triangle Protocol）

> 说明：参考图未单设编号 `06` 的章节，以下规则逐条汇总自参考图的页眉、色板、导航/Hero 演示及 `The Triangle Protocol` 卡片；最小安全留白、最小渲染像素尺寸及反白标志细节**图中未给出**。

1. **符号协议（`The Triangle Protocol`）**：
   - `▲` 永远为纯黑 `Carbon #000000`，纵横比 `1:1`，无边框、无背景填充、无外框容器。
   - `▲` 是整个视觉体系中**唯一允许使用 `#000000`** 的核心元素（以及同级单色图标）。
   - 允许出现的位置：导航词标左侧、CLI 命令前缀、首屏剪影、加载指示与折叠展开标记。
2. **字标与组合**：
   - 导航栏左侧由 `▲` + 词标组成，词标采用 `Geist Sans 14px / 500`。
   - 眉标/文档页眉可采用 `▲ <BRAND> · DESIGN.MD` 的全大写等宽组合。
3. **水印与第三方标志**：
   - 品牌/背景水印使用 `Ash #c9c9c9`。
   - 外部或合作方 logo 统一压灰为 `Slate #7d7d7d`，不保留原品牌彩色以维持黑白纸基调。
4. **Genshin-Go 品牌适配**：
   - 在 Genshin-Go 界面中不展示 Vercel 商标文字；保留上述「单色主符号 + `14px / 500` 词标 + 弱化灰水印」的排版与对比度协议，主符号替换为 Genshin-Go 自身标识。

---

## 07 本项目落地约定（Genshin-Go 桌面端映射）

本节仅说明目标规范如何映射到现有 NSH + Rust 工作台（`crates/workbench/src/launcher.rs`），**不修改现有代码或常量命名**；应用现状与既有设计稿的逐项差异清单已随 6e4ab9d 移除。

### 现有 Token 映射原则（浅色基线）

| 现有常量（`crates/workbench/src/launcher.rs`） | 当前浅色值 | 映射到本规范的目标值 | 映射说明 |
|---|---|---|---|
| `PAPER` | `#f4f5ef` | `Paper White #fafafa` | 主工作区画布与顶栏/侧栏统一纸白底，消除泛黄与两套底色差 |
| `SURFACE` | `#f5f8f7` | `Paper White #fafafa` | 与 `PAPER` 同色；导航与工作区靠 `1px #ebebeb` 边线区隔而非色差 |
| `CARD` | `#fffef8` | `Pure White #ffffff` | 卡片与输入框统一纯白底，替代暖白 |
| `BORDER` | `#dce4ea` | `Hairline #ebebeb` | 统一 `1px` 发丝描边；NSH 暂不支持多层 `box-shadow` 时，用 `1px #ebebeb` 单层实描边等效替代双层发丝圈 |
| `INK` | `#203832` | `Obsidian #171717` | 标题、正文主层级与深色实心按钮底色（正文大段描述可下沉一档至 `Charcoal #4d4d4d`） |
| `MUTED_INK` | `#586e65` | `Stone #666666` | 说明文字、辅助标签与时间戳；禁用态另用 `Ash #c9c9c9`，占位符用 `Smoke #a8a8a8` |
| `ACCENT` | `#215b49` | 主按钮 `Obsidian #171717`；确认/状态强调 `Terminal Green #297a3a` | 主操作从深绿收敛为近黑实心按钮（白字 `#ffffff`），终端绿专用于成功确认、链接与状态强调 |
| `CONTROL` | `#e0e8da` | `Ghost Outline`（透明/纯白底 + `1px #ebebeb` 描边，`#4d4d4d` 字） | 次按钮与轻控件去色块化，不再使用灰绿实底 |
| `NAV_ACTIVE_BG` / `NAV_ACTIVE_INK` | `#e1efea` / `#136658` | 浅中性底（`#ffffff` + `#ebebeb` 描边或纸白微差）+ `Obsidian #171717`（可选 `Terminal Green #297a3a` 指示） | 保持轻选中态，避免用大面积实心主色抢夺主操作权重 |
| `DIALOG_BACKDROP` | `#263744` | 中性半透明黑遮罩（如 `rgba(0, 0, 0, .4)`，精确透明度图中未给出） | 弹窗主体仍遵循 `Pure White #ffffff` + `1px #ebebeb` + `6px` 圆角，不加投影 |

### 桌面端执行补充边界

1. **禁止回退 NSH 默认 `theme()` 灰块**：所有输入框、表头与容器必须显式绑定本规范中性阶（`#fafafa` / `#ffffff` / `#ebebeb`），不得混入 NSH 默认 `theme().secondary`。
2. **圆角收敛**：新建或翻新组件时将卡片、按钮、输入框圆角统一收敛到 `6px`（目前 `launcher.rs` 按钮 `8px`、卡片 `10–12px` 属于待迁移现状）。
3. **字体与等宽数值**：NSH 桌面端优先配置 `Geist Sans` + `Noto Sans SC`（回退系统无衬线）与 `Geist Mono`（回退 `JetBrains Mono` / 系统等宽）；UID、版本号、祈愿抽数、时间与日志输出一律走等宽字体，中文标题严禁加负字距。
4. **深色模式与游戏语义色保留**：参考图未覆盖深色主题与抽卡星级（5★/4★/3★）、风险警告、删除危险态；深色主题与业务语义色保持 `AdaptiveColor` 独立定义，不与浅色无彩规则混为一谈。

---

## 应用图标

- **使用版本**：`agy-final-1`，老板于 2026-12-10 选定（agy 生成）。设计为紫蓝渐变圆角底 + 金色星环 + 白发蓝眼吉祥物，不重绘、不裁剪星环。
- **权威源**：`docs/design/icons/app-icon-source.png` 是唯一权威设计源图（1024×1024 原图归档）；`docs/design/icons/app-icon-master.png`（683×683）是处理后母版；`docs/design/icons/app-icon.ico` 与 `app-icon-16.png`、`app-icon-24.png`、`app-icon-32.png`、`app-icon-48.png`、`app-icon-64.png`、`app-icon-128.png`、`app-icon-256.png` 是导出物，禁止手工编辑，改设计替换源图后重新导出。文件构成、处理方式与导出命令见 [docs/design/icons/README.md](docs/design/icons/README.md)。
- **导出规则**：紧裁紫色圆角底至方框（不裁星环）；圆角外必须透明，不得带深色展示底或白底（避免黑角/白角）；边缘去混色并外延透明区前景色，缩放后不得有深色描边；ico 至少含 16 / 24 / 32 / 48 / 64 / 128 / 256。全部由 `docs/design/icons/export-icons.ps1` 从源图自动生成。
- **接入位置**：打包 exe 图标走 `nsh.json` 的 `"icon"`（指向 `app-icon-master.png`）；`cargo run` 开发构建的窗口/任务栏图标走 `apps/desktop/src/main.rs` 的 `AppOptions.icon`（指向 `app-icon.ico`）。
- **换图标同步清单**：替换 `app-icon-source.png` → 运行 `export-icons.ps1` → 确认 `nsh.json` 的 `"icon"` 仍指向母版（路径变化时同步修改；`main.rs` 按工作区布局查找 ico，仅当 ico 路径变化时同步）→ 重新打包并确认产物 exe 带图标（PowerShell `[System.Drawing.Icon]::ExtractAssociatedIcon`）→ 更新本节与 `docs/design/icons/README.md` 的版本与日期。
