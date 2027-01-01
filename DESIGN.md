# Genshin-Go 桌面工作台 UI/UX 规范（DESIGN.md）

本文件是 Genshin-Go 桌面工作台跨页 UI/UX 规范。可机检的令牌、字号、间距、圆角与动效常量单源定义在 [ui/design/tokens.ts](ui/design/tokens.ts)、[ui/design/typography.ts](ui/design/typography.ts)、[ui/design/spacing.ts](ui/design/spacing.ts)、[ui/design/motion.ts](ui/design/motion.ts)，由 `scripts/check-design-tokens.ps1` 与 [scripts/check-static.ps1](scripts/check-static.ps1) 零豁免校验。

## 权威来源与冲突仲裁

本仓库 UI/UX 权威顺序只在本节定义；其他文档、技能与脚本只引用本节，不另立顺序或“总入口”。发生冲突时按以下顺序自上而下裁决：

1. **owner 最新拍板**：聊天/待拍板项（如 Orca Needs you）与 [genshin-go-ui-rules](.agents/skills/genshin-go-ui-rules/SKILL.md) 中带日期的 owner 拍板记录。
2. **仓库规范与令牌**：本文档 `DESIGN.md`、[ui/design/tokens.ts](ui/design/tokens.ts)（含 [ui/design/components.tsx](ui/design/components.tsx) 原语契约）与 [GLOSSARY.md](GLOSSARY.md)。
3. **UI 规范、动效闸门与验收清单**：[nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md) 与 [motion-gate.md](.agents/skills/nsh-design-guides/references/motion-gate.md)（配合纯 Rust 框架技能 [nsh](.agents/skills/nsh/SKILL.md)），并与 [scripts/check-static.ps1](scripts/check-static.ps1) 零豁免门禁保持一致。
4. **设计流程**：单一设计流程入口 [ui-design-workflow](.agents/skills/ui-design-workflow/SKILL.md)，只定义方向探索、预览、交接与验收流程，不新增规范或数值。

发现规范冲突或文档与代码不一致时，先按上述顺序执行并显式上报 owner 裁决，不擅自合并改写。

---

## 01 基准参数与设计原则

**设计基调**：浅色为干爽沙米纸面 + 微暖象牙卡片 + 冷灰蓝墨字 + 低饱和琥珀金强调，像排版清晰的桌面工具而非炫彩营销页；深色仍为冷石板蓝配柔和冰白字与终端绿。

| 参数 | 目标值 | 说明 |
|---|---|---|
| `THEME` | `light` + `dark` | 双主题均必须完整可用，通过 `ui/design/tokens.ts` 的 `p()` 语义色板读取 |
| `DENSITY` | `compact` | 紧凑信息密度，服务多模块数据浏览与管理 |
| `GRID` | `4px` | 所有容器间距与内边距按 `4px` 网格步进（`0 / 1 / 2px` 仅用于边线与细件微调） |
| `ELEVATION` | 纯平 + `1px` 发丝边 | 不使用 `drop-shadow` 表达高度，靠 `PAPER` / `SURFACE` / `CARD` 明度差与 `1px BORDER` 区分层级 |
| `RADIUS` | 封顶 `6px` | 卡片、矩形按钮、输入框与弹窗一律 ≤ `6px` |

---

## 02 双主题语义令牌

所有工作台页面必须消费 [ui/design/tokens.ts](ui/design/tokens.ts) 的 `p()` 语义令牌。**严禁在 `ui/design/tokens.ts` 之外新增字面色值、`rgb()`/`hsl()` 颜色、纯黑正文背景或在业务组件中绕过语义令牌。**

令牌成员、浅/深主题取值、语义角色与限定用途以 `ui/design/tokens.ts` 的 `Palette`、`LIGHT`、`DARK`、`toneColors`、`alertColors`、`rarityIconColors` 为唯一来源与注释真源；本节只保留以下判断性规则，不再手写 token/hex 表：

- **焦点环**：由 `ui/design/tokens.ts` 的 `focusRing`（浅色 `#845e22` / 深色 `#83dfc3`）经 `ui/design/components.tsx` 导出的单一 `focusRing()` 统一绘制 `2px` 环与 `1px` 偏移；输入框统一经共享 `TextInput` 原语提供发丝边 + 该焦点环，业务页不得复制 `focusRing` 实现或另起焦点环颜色。
- **禁用态规则**：
  - 按钮与输入框：禁用态统一以透明度 `0.5` 表现并同步退出焦点环与点击响应；
  - 开关控件（`toggle_switch*`）：使用 `.disabled_style` 设置 `opacity(0.55)` + `DISABLED_INK`，并保留无障碍 `disabled: true`；
  - 禁止只改文字颜色而不禁用点击/焦点，或把不可交互原因留白（必要时在按钮旁或下方给出简短原因说明）。
- **表格行与列表行交互态**：悬停统一用 `navHoverBg`（卡片列表用 `cardHoverBg`）；选中态仅用 `navActiveBg` + `navActiveInk` 表面底色并声明 `selected` 无障碍状态（禁止前缘竖条）；聚焦由共享组件 `focusRing` 统一绘制。
- **`Tone` 四值语义映射**：`Tone::Neutral` / `Accent` / `Warning` / `Danger` 的背景、边框与前景令牌映射只在 `ui/design/tokens.ts` 的 `toneColors` / `alertColors` 定义；业务页与桥接不得复制映射表。
- **限定语义色边界**：`DIALOG_BACKDROP` 仅限全屏模态遮罩；禁用态、危险操作、成功/警告/正负/信息徽标、星级稀有度、能力图标槽位、抽数分段与合辑色板的具体 token 与值只在 `tokens.ts` 声明，禁止在业务模块另起字面色值或挪作一般装饰色。

### 非文本对比度、色觉包容与高对比度主题

1. **双主题 WCAG 对比度基线**：
   - 所有文本与徽标前景/背景组合满足 **WCAG 2.1 AA ≥ `4.5:1`**（包括正文、`NAV_ACTIVE_INK`/`NAV_ACTIVE_BG`、交互按钮三态、全部 `Tone` 与 `BadgeTone`、`CATEGORY_PALETTE` 搭配 `SOLID_BADGE_INK`）；
   - 所有非文本功能控件边界与图形满足 **WCAG 1.4.11 ≥ `3.0:1`**（`FOCUS_RING` 焦点环、`SWITCH_ON_TRACK`/`SWITCH_OFF_TRACK` 开关轨道与滑块、`progress_bar` 填充与 `PROGRESS_TRACK`、`status_dot` 状态点）；白色线稿能力图标（`ABILITY_ICON_BG` 圆底 + `ABILITY_ICON_INK`）双主题对比度均 ≥ `4.5:1`；
   - 上述两类比例由 `ui/design/tokens.ts` 的 `LIGHT`/`DARK` 调色板与双主题真实截图审校共同保证。
2. **发丝边 `BORDER` 的界定**：`BORDER`（`1px` 分隔线/卡片描边）属于低存在感结构辅助线，不独立承载 ≥ 3:1 交互控件辨识任务；可交互控件（按钮、输入框、开关）必须叠加底色明度差、悬停态及高对比 `FOCUS_RING` 确保可见边界。
   - **浅色三层平面门槛**：纯平无投影下由 `SURFACE`（暖沙侧栏/顶栏）/ `PAPER`（沙米画布）/ `CARD`（微暖象牙卡片）拉开三层明度：`CARD/PAPER ≥ 1.08:1`、`PAPER/SURFACE ≥ 1.06:1`、`CARD/SURFACE ≥ 1.15:1`，发丝边 `BORDER/CARD ≥ 1.40:1`、`CONTROL/CARD ≥ 1.20:1`；深色色板保持不变。`PillBadge` 胶囊使用统一高度与等宽数字：正向状态采用中性 `CARD` 底 + 发丝实线边 + 仅绿色勾选图标 + `INK` 墨字；待核验状态采用透明底 + 虚线 `BORDER` + 虚环图标；警告/危险保留语义浅底与图标；全部色值必须随 `colorScheme()` 响应式更新。`StatusChip` 以 done/pending/warning/danger 语义封装该状态徽标。
3. **不仅靠颜色传达状态**：`status_dot`、星级稀有度（`RARITY_*`）、抽数分段（`METER_*_FILL`）与警示横幅必须同步搭配中文文本、星级数字或语义图标，兼顾红绿/蓝黄色觉障碍用户。
4. **Windows 高对比度与强制颜色原则**：严禁把纯背景色作为唯一区分状态或选中态的手段；所有交互组件必须声明完整 `AccessibilityRole` / `AccessibilityState` 与显式 `border_1()` 结构边线，避免在系统高对比模式下丢失边界或状态。

---

## 03 字体、行高、DPI 缩放与 7 档桌面字号阶梯

工作台字号全仓严格收口为 [ui/design/typography.ts](ui/design/typography.ts) 的 `FONT_TIERS` 7 档白名单：`PAGE_TITLE`、`DETAIL_TITLE`、`CARD_HEADING`、`CONTROL`、`BODY`、`META`、`EYEBROW`。TSX 页面禁止白名单外字号字面量，统一从 `typography.ts` 导入常量；各档字号数值、推荐字重、对应原语与典型用途以 `typography.ts`、`ui/design/components/` 源码与 TSX 契约测试为准，本节不复制数值表。

**排版刚性规则**：

1. **中文禁止负字距**：中文标题与标签不得使用负 `letter-spacing`。
2. **等宽数字对齐**：UID、版本号、祈愿抽数、时间、时长、文件大小与数量统计必须链式调用 `.tabular_nums()`（或直接用 `tabular_value` / `property_line_tabular`），避免数字变化导致列宽抖动。
3. **文本颜色不染色**：除错误（`DANGER_INK`）、成功/强调（`ACCENT`）与限定业务语义外，正文只在 `INK` / `BODY_INK` / `MUTED_INK` 三档内选色。
4. **列表条目三层视觉层级**：列表行、成就条目与结构化记录严禁标题/描述/元信息同字号同字重扁平堆砌，须明确区分：① `item_title`（`CONTROL` `SemiBold` `INK`）+ 语义徽标 → ② `muted_text`（`BODY` `MUTED_INK`）→ ③ `meta_text`（`META` `MUTED_INK` `.tabular_nums()`）。
5. **去复读与克制提示**：左侧导航已具名的页面不写复读标题的页头副标题；无动作或一切就绪的空闲态直接返回 `None`，禁止渲染「暂无操作结果」「默认目录已载入」等占位提示框。
6. **字重分层（仅 `600 / 500 / 400` 三档）**：禁止回潮 `700` 或更重字重。`600`（SemiBold）用于页面/卡片/详情/列表条目标题、强调型主数值与关键状态；`500`（Medium）用于按钮、页签、筛选芯片、导航选中项、分节小标题与字段标签；`400`（Regular）用于正文、描述、元信息、未选中选项与 `PAGE_TITLE` 页标题。
7. **可见字段标签与 `LABEL_SPINE`**：搜索框、路径输入、窗口尺寸与插件数值等表单控件必须有可见字段标签（`FormRow`、筛选工具栏内的 `InlineField` 或高密度非工具栏行的 `CompactField`），不得只依赖 `placeholder` 或 `accessibilityLabel`；标签列统一使用 [ui/design/spacing.ts](ui/design/spacing.ts) 的 `LABEL_SPINE`（配合 `SPACE_3` 列间距），窄窗可换行但不隐藏标签。筛选工具栏内一律使用 `InlineField`：可见 `META`/`500` 标签与控件同一行、垂直居中、间距 `INLINE_FIELD_GAP`，与控件 `accessibilityLabel` 一致；`CompactField` 仅保留给非工具栏的高密度内联行，仍是“可见 `META` 标签位于输入上方”的登记例外。

### 字体族、行高与 Windows DPI 缩放

- **字体族策略**：桌面端默认由 NSH 渲染引擎回退到 Windows 系统无衬线字体栈（英文/数字 `Segoe UI`、中文 `Microsoft YaHei UI`）；工作台界面**不**为普通数值整段切换等宽字体，数值对齐统一依赖 `.tabular_nums()`（仅命令行片断/诊断路径允许等宽呈现）。
- **行高规则**：保留 NSH 默认行高以保证中文汉字上下留白充足，禁止通过负外边距或写死过小高度压扁行高导致字形裁切。
- **Windows DPI 与系统文本缩放**：在 Windows `100% / 125% / 150%` 系统缩放下，含文字的按钮、卡片、状态条与标签不得写死容易截断中文的窄宽度或固定多行高度，必须采用自适应内容尺寸、`px`/`py` 内边距与 `.min_w(px(0.0))` / `.flex_wrap()` 保证文字不重叠、不溢出。

---

## 04 圆角、图标系统、控件尺寸、间距网格与窗口外壳

### 圆角标尺（仅 3 档 + 同心内圆角）

圆角只允许 [ui/design/spacing.ts](ui/design/spacing.ts) 的 `RADIUS_INDICATOR`（细件指示条、极小进度微件，**不用于**侧栏或列表的选中竖条）、`RADIUS_INNER`（嵌套在 `RADIUS_CONTROL` 外框内的同心子按钮，如 `segment_button`）、`RADIUS_CONTROL`（卡片、主/次/危险/图标按钮、输入框、弹窗面板、警示条，**严禁更大圆角**）三档；胶囊只允许共享原语 `ui/design/components/`（经 `ui/design/components.tsx` barrel 导出）内的开关、徽章、进度条与状态点/头像使用，业务页面禁止自造胶囊形状。各档具体数值以 `spacing.ts` 为准。

### 选中态表达

- 侧栏导航项、列表行、可选卡片的选中态**只通过选项自身表面**表达：`NAV_ACTIVE_BG` 选中底 + `NAV_ACTIVE_INK` 文字/图标（可加粗）。
- **禁止**用前缘竖条、左侧色块或单侧边框（`border-l` 一类）标示选中：它破坏选项的圆角轮廓，并在已按文字对齐的列上多出一条竞争边线。
- 选中态必须同时声明 `AccessibilityState.selected`（导航项另加 `current: Page`），不能只靠颜色传达。
- 侧栏底部账号卡与导航项同一口径：选中只用 `NAV_ACTIVE_BG` + `NAV_ACTIVE_INK`（可加字重），禁止叠加 `ACCENT` 描边；副标题显示完整游戏 UID，悬浮 `styled_tooltip` 给出完整 UID。

### 图标系统

- **图标库与 SVG 规范**：工作台图标统一采用 Lucide 风格内联 SVG（集中定义于 [ui/design/icons.ts](ui/design/icons.ts)），规范为 `viewBox="0 0 24 24"`、`fill="none"`、`stroke="currentColor"`、`stroke-linecap="round"`、`stroke-linejoin="round"`，全量统一 `stroke-width="2"`。
- **尺寸档位**：统一消费 [ui/design/components.tsx](ui/design/components.tsx) 的 `ICON_*` 档位并通过 `Icon` 渲染：`IconSize::Small` 行内装饰或紧凑条目、`IconSize::Medium` 顶栏/侧栏导航与纯图标按钮标准、`IconSize::Large` 独立空态/详情显著图标；具体像素值以共享原语源码为准。
- **取色与纯图标按钮**：图标默认跟随 `INK` / `MUTED_INK`，选中态跟随 `NAV_ACTIVE_INK`；纯图标按钮统一调用 `icon_button`（内置 `IconSize::Medium` 图标，必配动态 `.label(...)` 与 `.tooltip(...)`，尺寸以共享原语为准）。
- **禁用字符伪图标**：严禁使用 Unicode 字符（如 `✓ ▾ ⋯ × →`）或 emoji 替代功能按钮图标或状态符号。

### 三级容器语义与去卡套卡

纯平终端界面靠三层稳定表面建立层级，**禁止卡片套卡片**（`Card` 内不得再嵌 `Card` 或带边框的浮层卡片）：
1. **画布层（`PAPER`）**：一级 `Scroll` 页面背景，只承载 `launcher-page-shell` 内边距与居上限宽。
2. **卡片层（`Card`）**：`CARD` 底色 + `1px BORDER` 发丝边 + `RADIUS_CONTROL` 圆角 + `SPACE_4` 卡片内边距，承载一个语义区块；卡片标题用 `CardHeading`，操作放 `ActionRow` / `ToolbarCard`。
3. **卡内分组层**：卡片内部不再起第二张卡片，改用 `SURFACE` / `CONTROL` / `SUBTLE_CELL_BG` 平面底色分组，组间用共享 `Hairline`（`1px BORDER`）分隔；可点击行用 `SelectableButton` / `FilterChip` 的选中表面，不再叠加第二层描边卡片。

### 4px 间距网格与控件尺寸刻度

以 [ui/design/spacing.ts](ui/design/spacing.ts) 为唯一常量源：间距常量 `HAIRLINE`（发丝边/分隔线）、`MICRO`（分段控件等微内距）、`SPACE_1`–`SPACE_7`、`LABEL_SPINE`（`FormRow` / `SettingsRow` / `PropertyRow` 等表单与键值列的统一可见标签列宽）与控件/工具栏尺寸常量的数值均在该文件定义，本节不复制数值。

- 所有 `.p()`、`.px()`、`.py()`、`.gap()` 必须落在 `SPACE_1` 网格步进上（仅 `HAIRLINE` / `MICRO` 级别的边线与微内距例外）。
- 常用标准节奏：页面内边距宽窗用 `SPACE_7` / 窄窗用 `SPACE_3`，区块间距用 `SPACE_3`–`SPACE_4`，卡片内边距用 `SPACE_4`，弹窗内边距用 `SPACE_6`；按钮/输入框/导航项/分段/开关/状态点/进度条/数据表等控件尺寸刻度以 `spacing.ts`、共享原语源码与 TSX 契约测试为准。

- **同行对齐约束**：同一水平工具栏或表单操作行内的按钮与输入框保持 `CONTROL_HEIGHT` 视觉高度对齐与垂直居中（`alignItems: "center"`）。

### 窗口外壳、响应式断点与防溢出

默认/最小窗口尺寸、持久化设置与平台适配见 [nsh.json](nsh.json)、[apps/desktop/src/lib.rs](apps/desktop/src/lib.rs) 与 [crates/core/src/settings.rs](crates/core/src/settings.rs)；侧栏/顶栏、内容区三档限宽、Hero 高度、窄窗阈值与网格列数切换统一以 [ui/design/spacing.ts](ui/design/spacing.ts) 的 `SIDEBAR_*`、`TOPBAR_HEIGHT`、`CONTENT_*_MAX_WIDTH`、`HERO_MAX_HEIGHT`、`NARROW_CONTENT_WIDTH`、`OVERVIEW_*_COLUMN_WIDTH`、`TIGHT_CONTENT_WIDTH` 为常量源，调度归属见 [ui/shell/AppShell.tsx](ui/shell/AppShell.tsx) 及页面窗口宽度信号。

- 默认桌面启动为宽屏工作台布局；屏幕工作区不足时由 NSH 按可见边框与任务栏工作区等比约束并居中，不把标题栏或底部挤出可见工作区。最小窗口尺寸是全工作台无水平越界与信息可操作的下限基线。
- 顶栏承载侧栏切换、品牌标与深浅模式按钮；隐藏系统标题栏（`TitleBarStyle::Hidden`）后按 `title_bar()` 报告的系统控制区宽度留左右安全留白，整条可拖拽，最小化/最大化/关闭由平台绘制并响应。侧栏展开/收起只由用户手动切换并持久化，不做视口自动折起。
- 内容区三档居中限宽避免窄单栏阅读行长失控或高密度页被挤压；Hero 在宽窗并排、窄于 `NARROW_CONTENT_WIDTH` 时改为文案在上、立绘在下的纵向布局并允许高度自适应；祈愿/图鉴、背包与账户总览的网格列数按 `spacing.ts` 阈值切换，避免窄窗拥挤、孤行或纵向拉长。
- **防溢出强制写法**：所有弹性子容器（`flex_1` / `flex_row` 内文本或包裹容器）必须显式补 `.min_w(px(0.0))` 或 `.flex_wrap()`，确保最小窗口、中间测试视口与默认宽屏视口下均零水平越界。

---

## 05 页面骨架、`ui/design/` 组件边界与 NSH 0.12.0 适配

### 分层契约（TSX 表现层与纯 Rust 原生服务分离）

```text
nsh-core / nsh-base (桥接运行时、原生窗口、键盘焦点、Dialog 生命周期、无障碍原语)
ui/ (全部 TSX/TS 界面源码)
  ├── App.tsx / shell/AppShell.tsx  隐藏标题栏、导航栏、设置页与页面编排；BridgeHost Ready 握手后才挂载
  ├── design/tokens.ts              唯一双主题语义调色板 p() 与 Tone 映射
  ├── design/spacing.ts             间距网格、圆角上限、侧栏/顶栏与响应式断点常量
  ├── design/typography.ts          7 档桌面字号白名单（见 ui/design/typography.ts）
  ├── design/icons.ts               Lucide 风格 SVG 图标集（stroke-width="2"）
  ├── design/components.tsx         共享原语 barrel（保持 ./components 导入契约）
  ├── design/components/            按组件拆分的单文件原语：Icon / Button / IconButton / Card / Avatar /
  │                                 CardHeading / StatusDot / PillBadge / RarityBadge /
  │                                 RarityIcon / AlertBanner / NoticeBanner / ToastStack / Popover / ProgressBar / DisclosureSection / SegmentedControl /
  │                                 ToggleSwitch / SwitchRow / Pagination / FormRow / PropertyRow / CompactField / InlineField / TextInput /
  │                                 ModalDialog / EmptyState /
  │                                 ConfirmDialog / ContentDialog / FilterChip / SelectableButton / QuietLink /
  │                                 PageHeader / ToolbarCard / FilterBar / ToolbarGroup / PageTabs / SelectControl / Hairline / StepIndicator /
  │                                 Checkbox / StatusChip / CountBadge / DataTable / SubtleCell 与共享私有辅助 internal.ts
  ├── home / game / account / plugins / wishes / profile / encyclopedia / achievements / inventory
  └── shell/notifications.tsx       全局通知栏与顶栏通知中心 API
      shell/notification-center.tsx 顶栏铃铛、会话通知记录与 Popover 面板
        │
        ▼  业务页只组合 ui/design 语义原语与桥接快照
crates/core (领域、存储、抓包、资料计算；不依赖任何 nsh-* crate)
crates/workbench (纯 Rust 服务、Native* 桥接投影、BridgeHost / fixture feature 离线夹具宿主)
apps/desktop (NSH 原生模块注册与窗口启动选项；不承载界面视图)
```

### `ui/design/` API 约定

- **强类型与语义 Props**：共享组件通过显式 Props 暴露语义变体与状态（如 `Button variant/icon/tooltip`、`IconButton icon/label/tooltip`、`ConfirmDialog open/title/description/confirmLabel/destructive/restoreFocus`、`ContentDialog`、`ToggleSwitch checked/label`、`SegmentedControl value/options`），不向页面透传裸色值或裸圆角数值。
- **防注释性文案的槽位收口**：共享原语不提供复述标题的 `subtitle` 槽位，也不提供诱导“说明书”的常驻描述槽位：`ContentDialog` 与 `SwitchRow` 不设 `description`；`FormRow` 只保留短 `error` 不设 `hint`；`EmptyState.message` 可选，仅允许一句可操作原因，禁止教程或背景科普；`ConfirmDialog.description` **只保留给高危/不可逆确认**（删除对象如完整 UID、不可逆范围、是否保留本地数据/授权）；`CardHeading` / `Card` 不提供页头副标题参数。开发新原语时同样不得新增复述型或教学型文案槽位。
- **扩展而非页内重塑**：遇到新变体或新徽章/进度/弹窗样式时，先在 `ui/design/` 增加语义令牌与原语并补相应 TSX 测试与截图证据，再供 `ui/` 页面调用，禁止在业务页临时拼装样式覆盖。
- **常量单源**：字号只从 [ui/design/typography.ts](ui/design/typography.ts) 导入 `PAGE_TITLE`、`DETAIL_TITLE`、`CARD_HEADING`、`CONTROL`、`BODY`、`META`、`EYEBROW`；间距/圆角/断点只从 [ui/design/spacing.ts](ui/design/spacing.ts) 导入；颜色只从 [ui/design/tokens.ts](ui/design/tokens.ts) 的 `p()` 读取。

### NSH 0.12.0 已知框架边界与适配规则

| 框架行为 | 本仓强制适配规则 |
|---|---|
| NSH 默认正文与缺省颜色不匹配沙米浅色/冷石板深色双主题 | 所有文本显式使用 `typography.ts` 字号常量与 `p()` 语义色；所有边线显式传 `p().border` |
| TSX 弹性行内长文本/长路径可能挤出窄窗 | `flex: 1, minWidth: 0` 或 `flexWrap: "wrap"`；一级页面内容限制在 `CONTENT_*_MAX_WIDTH` 内居中 |
| 业务 TSX 直接挂载原生 `AlertDialog` / `Dialog` 会绕过共享焦点与默认取消合同 | 高危确认复用 `ConfirmDialog`，内容表单复用 `ContentDialog` / `ModalDialog`；`scripts/check-static.ps1` 零豁免拦截 |
| 组件函数只运行一次，信号值需在 JSX/响应式属性或回调中读取 | 页面状态放在信号中，通过表达式或 `<If when={...}>` / `<Each of={...}>` 渲染动态内容 |
| 原生运行时安装前页面若提前订阅会得到默认快照 | 根 TSX 通过 `BridgeHost` / `FixtureHost` / `ProfileHost` 的 `Ready` 事件握手；订阅用 token 释放并防止陈旧 Promise 快照覆盖回调 |
| TSX 运行时无法直接承载业务/数据/平台服务 | 页面只消费 `genshin-go/native` 强类型读取模型与动作；Rust 侧保留领域服务、分页、归档与平台访问 |

### 权威复用原语目录

所有工作台页面共享同一 TSX 外壳与 `ui/design/components.tsx` 原语，禁止另起炉灶拼接顶栏/页头或重复造轮子。本表只保留语义角色、原语归属与选择边界；具体像素尺寸、token 名与几何/交互契约以 [ui/design/tokens.ts](ui/design/tokens.ts)、[ui/design/spacing.ts](ui/design/spacing.ts)、[ui/design/typography.ts](ui/design/typography.ts)、`ui/design/components/` 源码与对应 TSX/黄金测试为准，本节不再复制数值：

| 语义角色 | 权威原语（`ui/design/components.tsx` 与 `ui/design/icons.ts`） | 选择边界与禁用规则 |
|---|---|---|
| 页面容器与页头 | `PageHeader` / `ToolbarCard` / `FilterBar` / `ToolbarGroup` / `PageTabs` + `Scroll` + `launcher-page-shell` + `CONTENT_*_MAX_WIDTH` | 唯一页头 + 右侧操作行；筛选工具栏用 `ToolbarCard`（成就/已拥有角色）或紧凑 `FilterBar`（背包），左右 `ToolbarGroup` 窄屏整体换行；已删除 `PageToolbar`，页面不得自写工具栏组件；`PageTabs` 为即时下划线页签。 |
| 主操作按钮 | `Button variant="primary"` | **同一视口/同一决策组最多 1 个**；变体自动匹配主色前景，禁止页面手写主色背景；可带前置/后置图标。 |
| 次操作按钮 | `Button variant="secondary"` / `outline` / `ghost` + `size="xs"` / `sm` | 按语义直接组合三档变体；筛选工具栏「重置/清空筛选」统一 `ghost` + `xs`，设计稿紧凑动作映射 `sm`，既有 `xs` 档不回归；带边界同级动作优先 `outline`；`loading` 锁定测量宽度并提供 `busy` 语义。 |
| 危险确认按钮 | `ConfirmDialog destructive` / `Button variant="danger"` | 不可逆删除/移除主危险操作；禁止页面手写危险底色。 |
| 纯图标与内联图标 | `IconButton` / `Icon` + `ICON_*` | SVG 统一 `stroke-width="2"`；`IconButton` 必配 `label` + `tooltip`；禁止 Unicode/emoji 伪图标。 |
| 高危/内容弹窗 | `ConfirmDialog` / `ContentDialog` / `ModalDialog` | 高危确认默认焦点在取消、Tab 循环、Enter/Esc 默认取消、关闭归还触发按钮焦点；内容弹窗复用焦点陷阱与安全关闭；业务页不得裸用 `AlertDialog`/`Dialog` 或手写弹窗骨架。 |
| 分段单选与下拉 | `SegmentedControl` / `SelectControl` / `TextInput` | 自带选项组与 roving arrow 焦点，互斥选项禁止并排放两个主按钮；`SelectControl` 菜单项仅用 `navActiveBg` / `navActiveInk` + 悬停底色区分选中；筛选工具栏内选择器与搜索框统一 `size="sm"`，宽度消费 `ui/design/spacing.ts` 的 `TOOLBAR_*` / `FILTER_BAR_*` token，窄窗可收缩不溢出。 |
| 筛选芯片与可选项 | `FilterChip` / `SelectableButton` / `QuietLink` / `StepIndicator` / `Checkbox` | 芯片、选项、跳转、步骤与勾选只组合共享原语；祈愿 W-06 透明 pill 用 `FilterChip variant="pill"`；禁止页面自写 chip/pill 样式。 |
| 表单行与字段标签 | `FormRow` / `InlineField` / `CompactField` + `LABEL_SPINE` | 字段必须有可见标签；筛选工具栏内只用 `InlineField`（标签与控件同行），`CompactField` 仅限非工具栏高密度内联行（标签在上）；禁止只用 `placeholder` 或 `accessibilityLabel`；不新增说明性 hint 槽位。 |
| 常规/可点击卡片与空态 | `Card` / `SubtleCell` / `EmptyState` / `CardHeading` | 禁止卡片套卡片；`Card` 默认与 `nested` 变体、`onPress` 共享悬停/按压/焦点环；卡内无框平面分组与指标格用 `SubtleCell`；业务页不得自绘卡片壳；`Card` 保持子按钮与分段控件固有宽度；独立按钮放 `ActionRow`；空态给出唯一主引导 CTA。 |
| 渐进披露区块 | `DisclosureSection` | 历史明细、日历/大量校验与空闲替代安装面板默认折叠；标题条悬停提亮、箭头旋转与展开经 `Collapsible(reveal, SPRING_DISCLOSURE)` 平滑推动内容（守卫 `reduceMotion()`），计数以右对齐等宽徽标呈现。 |
| 警示横幅与语义输入框 | `AlertBanner` / `NoticeBanner` / `TextInput` | 警示/降级用带语义图标的 `AlertBanner`（支持尾部紧凑操作钮），正向提示保持中性底 + 仅绿色图标；桥接 `{ tone, message }` 统一经 `NoticeBanner` 映射；输入框经 `TextInput` 统一焦点环/清空/错误态并按字段语义限宽；空闲无事不渲染「暂无…」占位。 |
| 表格与数据列表 | `DataTable` | 统一表框/可排序表头/紧凑行，数值右对齐 `tabular-nums`；行选中仅 `navActiveBg` / `navActiveInk` 表面（严禁前缘竖条）；排序由 `sort` / `onSortChange` 受控；超长虚拟长表保留 `List` 底层实现。 |
| 浮层与提示 | `Popover` / `ToastStack` | `Popover` 锚定触发源、纯平零投影、可打断、Esc/外部点击关闭并归还焦点（参数见 `ui/design/motion.ts`）；`ToastStack` 固定右下角非阻塞、最多 3 条、可手动关闭、`danger` 不自动消失。 |
| 提示与焦点工具 | `Tooltip`、`ViewRef`、`controlRef` | 禁止手写悬浮样式或绕过焦点管理；非控件表面的信息 tooltip 必须配可键盘聚焦的 `IconButton` 入口。 |
| 页内键值行 | `PropertyRow` | `regular` / `compact` / `stacked` 变体及统一标签列；同一信息不在页面正文重复堆叠第二条状态行；已删除 `StatusStrip`。 |
| 分页与翻页条 | `Pagination` / `pageWindow` | 统一总页数、越界夹紧、筛选归零与页码窗口；翻页条统一置于列表底部；保持既有 `testId` 契约与 `{testID}-page-{n}`；窄窗换行且按钮不压缩。 |
| 轻量状态徽章与进度原语 | `PillBadge` / `StatusChip` / `RarityBadge` / `RarityIcon` / `StatusDot` / `ProgressBar` | 胶囊与线性/分段进度条只由共享原语封装，业务页禁止自造胶囊；正向状态仅图标着绿、待核验为虚线边 + 虚环；`RarityIcon` 拥有 1–5 星扁平槽位与 `ability` 模式能力图标槽（必带可访问标签，双主题令牌见 `tokens.ts`）；角色/武器/圣遗物/物品图标统一复用。 |
| 分隔线与开关选中态 | `Hairline` / `ToggleSwitch` / `SwitchRow` | `Hairline` 提供统一 `1px BORDER` 发丝分隔；开关沿用统一尺码与无障碍状态；选中态只用 `navActiveBg` / `navActiveInk` 表面。 |

### 筛选工具栏原语与迁移门禁（#330 Phase 1 + Phase 2 Batch 0）

- **原语组合**：筛选工具栏统一写为 `ToolbarCard`（成就/已拥有角色）或 `FilterBar`（背包紧凑变体）→ 左 `ToolbarGroup`（状态分段、筛选芯片、内联字段）+ 右 `ToolbarGroup align="end"`（搜索、`Button variant="ghost" size="xs"` 重置、只读摘要/批量动作）。子项垂直居中、右侧组以 `margin-left:auto` 贴右，窄屏整体换行但不产生孤立第二行芯片；卡片底/边框/圆角/内边距/gap 与控件高度、宽度、字号全部集中在 [ui/design/spacing.ts](ui/design/spacing.ts) 的 `TOOLBAR_*` / `FILTER_BAR_*` / `CHIP_*` / `BUTTON_XS_*` / `BUTTON_SM_*` / `INLINE_FIELD_GAP` token，业务页不得写散落字面量。
- **原语选择**：工具栏内标签用 `InlineField`；选择器与输入框用共享 `size="sm"`；筛选用 `FilterChip`（祈愿 W-06 透明 pill 用 `variant="pill"`）；重置用 `Button ghost xs`；设计稿紧凑动作映射 `Button size="sm"`，既有 `md`/`xs` 不回归。精确尺寸与选择边界以 `ui/design/spacing.ts`、组件源码与契约测试为准。
- **静态门禁与 allowlist**：`scripts/check-static.ps1` 规则 8 禁止业务页裸用已删除的 `PageToolbar` 历史写法、工具栏块内堆叠 `CompactField`、以及页面自写 `*Toolbar*` / `*FilterBar*` / `*Chip*` 组件或 `chipStyle`/`toolbarStyle` 样式；未迁移页面按文件登记在脚本内的 Phase 1 allowlist，Phase 2 每完成一页即删除一条，最终清空。现有逐页审计、共享原语缺口与 Phase 2 批次见 [docs/design/filter-toolbar-audit.md](docs/design/filter-toolbar-audit.md)。
- **契约与黄金截图**：共享原语契约在 `tests/.fixture/tsx-toolbar-primitives.test.tsx`（覆盖 `.chip`、`.gg-pill-btn` pill、`Button sm/xs`、`FILTER_BAR_SEARCH_WIDTH_220`），成就页 1920×1280 几何与文案契约在 `.windows/achievements-redesign.test.tsx`；成就页 1920×1280 浅/深黄金基线位于 `tests/screenshots/golden/achievements/`，用 `./scripts/check-ui-golden.ps1`（自动枚举 `tests/screenshots/golden/<page>/<page>-{light,dark}.png` 并调用 `capture-ui.ps1 -Seeded` 对比，支持 `-Page <page[,page]>` / `-UpdateBaseline` / `-MaskRegion x,y,w,h`）重复执行像素/区域 diff；后续批次只需提交新的 `<page>/` 基线目录即可接入。

### 高频复合模式规范与待收敛原语

1. **页签（Tabs）**：内容区顶层分页签采用横向排布，当前激活项以加粗文字 + 精细 `accent` 底部下划线指示条（无轨道框、`0ms` 即时切换；互斥选项组改用抬升滑块的 `SegmentedControl`）标识；页签状态保存在页面信号中，不引入新的 Rust 视图原语。
2. **数据表格（Table）**：表头使用 `META` 半粗文字与 `TABLE_HEADER` 高度，数值/时间/抽数列右对齐并设置 `fontVariant: ["tabular-nums"]`；表头/行高与紧凑密度以 `DataTable` 原语源码与契约测试为准；排序与筛选状态必须显式可见且可一键重置；筛选/翻页后按领域主键保留当前选中项；行选中仅用 `navActiveBg` / `navActiveInk` 表面（严禁左竖条）；超长表格（祈愿记录、背包、成就）保留现有 `List` 异步虚拟长表实现，优先由 Rust 侧分页投影，窄窗下允许内部横向滚动。
3. **非阻塞通知（Toast）与 `AlertBanner` 分工**：需要留存页面上下文的错误、权限受限、离线降级与前置引导使用内联 `AlertBanner` 或 `GlobalNotificationBar`；短暂操作回执若使用 Toast，须非阻塞、不遮挡主按钮、可手动关闭、且**绝不**用自动消失 Toast 替代失败错误态。
4. **加载态选型**：< `300ms` 瞬时更新直接静默完成不闪占位；可量化进度任务（下载、校验、同步进度）使用 `ProgressBar` + 中文阶段/百分比；不可量化局部异步刷新使用内联状态文案并禁用重复触发按钮，禁止伪造零值或遮罩锁死整页。
5. **滚动归属**：一级页面垂直主滚动归属外层 `Scroll`（避免内外双垂直滚动条互相抢滚轮）；内部表格仅在窄窗下启用横向滚动（或限高大列表独立滚动）；同页筛选切换回顶部，一级页面切换默认保持页面已挂载状态以保留筛选/搜索体验。
6. **分页与翻页条位置**：所有列表翻页条统一置于列表底部，列表顶部最多保留只读的计数/状态文本；Achievements 主列表与合辑列表、Wishes 明细、Inventory 列表与快照历史、Encyclopedia 列表与详情链接、Profile 养成计划与候选列表一致遵循，避免同页出现顶部/底部两套翻页条。

---

## 06 UX 交互与体验契约

### 1. 五态完备矩阵与桌面专项态

凡数据驱动页面或异步交互区域，设计、规格与实现必须显式定义以下五态（不适用某态时须在规格中说明原因）：

| 状态 | 必须满足的体验契约 | 禁止行为 |
|---|---|---|
| **空态（Empty）** | 清晰说明前置条件缺失或记录为空的原因，给出**唯一主引导 CTA**（如未选 UID 时提示「尚未选择游戏 UID」并引导「前往账号管理」） | 禁止渲染残缺表格、空骨架或伪造 `0` 数据 |
| **加载 / 进行中（Loading / Busy）** | 明确提示当前阶段与进度；禁用同一任务的重复触发按钮；耗时操作提供安全的**取消**或**跳过**出口 | 禁止静默无反馈卡死或允许连点重入 |
| **正常态（Populated）** | 核心状态与主任务置顶，同页最多 1 个主按钮；次要明细下沉至列表或详情视图 | 禁止同一页面堆砌重复状态条或过度嵌套卡片 |
| **部分成功 / 离线降级（Partial / Degraded）** | 保留已成功的数据与可用功能；用非阻塞提示条说明缺失项或离线回退原因，并提供手动重试/检查入口 | 禁止因单条元数据/图片缺失整页报错阻塞 |
| **错误态（Error）** | 使用玩家可理解的中文说明失败原因与下一步可行操作（重试、重新授权、更改目录等），保留用户已有有效状态 | 禁止静默吞错（`let _ =`）或向玩家裸抛底层堆栈/内部键名 |

**桌面工作台专项状态补充**：

| 专项态 | 必须满足的体验契约 |
|---|---|
| **首次使用 / 未配置** | 明确指出缺少目录/账号等前置配置，提供一步到位的设置或定位入口，不展示空白卡片 |
| **权限不足 / 需要管理员（[ADR 0010](docs/adr/0010-elevation-handshake.md)）** | 提权前或取消 UAC 后说明受限能力范围（如安装修复或内置抓包），并提供非提权的只读查看或「直接启动游戏」降级出口 |
| **只读态** | 当游戏内代理未连接或账号未授权时，显式提示只读原因并禁用写入按钮（保留已有本地快照与预设的完整浏览能力） |
| **数据过期（Stale）** | 显式标注上次采集或更新时间（含时区/相对说明），在顶部或状态条旁提供显式刷新/重新同步入口，不将旧数据伪装为实时状态 |

### 2. 高危与不可逆操作合同

删除本地历史记录、移除账号授权、清空游玩时间、批量变更成就状态、启用插件注入等高危或不可逆操作必须遵守：

1. **二次确认**：必须弹出独立确认浮层（复用 `ui/design/components.tsx` 的 `ConfirmDialog`，涉及不可逆数据清理时要求展示确认对象如完整 UID 或明确范围）。
2. **模态焦点隔离**：由 `ConfirmDialog` / `ContentDialog` / `ModalDialog` 封装原生模态作用域，使 `Tab` / `Shift+Tab` 仅在弹窗内循环。
3. **安全键盘默认**：弹窗打开后默认焦点与 `Enter` 行为指向**安全项（「取消」）**，不可误触确认；`Esc` 必须安全关闭弹窗；关闭后通过保存并传入 `ConfirmDialog` 的 `restoreFocus` 归还焦点到触发按钮。
4. **语义着色**：不可逆确认按钮使用 `ConfirmDialog destructive` 与危险语义色，不得伪装成常规主操作或强调色（浅色琥珀金 / 深色终端绿）。

### 3. 键盘与无障碍合同

- **禁止裸点击**：业务 TSX 中所有可点击元素**必须**复用 `Button` / `IconButton` / `ToggleSwitch` / `SegmentedControl` 等共享原语（底层挂载 `nsh/base` 语义控件并处理焦点环），不在业务代码中绕过键盘焦点系统。
- **组内方向键（Roving Focus）**：分段控件、横向页签栏与可选列表应支持 `Left` / `Right`（或 `Up` / `Down`）在同组内巡航焦点，`Tab` 跳出该控件组。
- **全局快捷键约定**：如为页面接入全局快捷键（如 `Ctrl+F` 搜索、`Ctrl+,` 设置、`F5` 刷新），必须遵循 `0ms` 动效频率闸门，并在对应触发控件的 `tooltip` 文案内显式标注快捷键组合。
- **输入框稳定挂载**：遵循 [CODING_STANDARDS.md](CODING_STANDARDS.md) 规定，输入框保持稳定节点与受控值，避免在输入时重建导致丢字或光标跳动。
- **语义标签与读屏验收**：声明正确的 `role` / `accessibilityLabel` / `accessibilityState`（`selected` / `checked` / `expanded` / `disabled`）并保留 `accessibilityRole` 语义；**所有纯图标按钮必须同时提供 `label` 与 `tooltip`**；新页面或重大交互改版须使用 Windows **讲述人（Narrator）**走通主流程。

### 4. 玩家文案与格式合同

#### 零注释性 UI 文案硬规则（No Commentary Copy）

界面文字只承载**不可推断的信息**：真实数据/状态元信息、可操作错误与禁用/只读原因、高危操作的对象与后果。任何“补充说明”式文字一律删除，不因页面看起来空或控件含义“需要解释”而添加。具体红线：

1. **禁止复述型副标题**：左侧导航或页面主标题已经具名的页面/卡片/区块，不再用副标题重复概括标题、罗列控件或写区域职责；页头只保留标题与操作按钮，卡片只保留标题与真实内容。
2. **禁止控件说明书**：开关、按钮、输入框、列表不写“点击后可……”“开启后将……”“保存后立即生效”“保存位置由你选择”“留空表示不限制”等显而易见的操作教程；控件标签与当前状态自身必须表意清晰，必要的格式只放在极简占位符（如 `9–10 位数字 UID`）。
3. **禁止实现细节泄露**：不解释 UID 隔离/数据空间存储原理、不随 UID 切换、缓存/懒加载/离线占位、默认折叠、自动保存周期、截断行数、后台重试、环境变量或开发宿主/隔离数据目录机制；玩家只看得到可感知状态、计数与动作结果。内部术语（`GOOD`、`GUID`、`goodKey`、`内部 ID`、`SQLite`、`DPAPI`、`普通启动`、`补签`、`保底上限` 等）零出现。
4. **禁止说教型空态/引导段落**：空态 = 简洁原因 + 唯一明确主 CTA（如「尚未选择游戏 UID」+「前往账号管理」）；不得写“下一步：点击……并登录……同步完成后……”等大段教程、科普或结果预告。无动作或一切就绪的空闲态直接返回 `None`，禁止渲染占位提示框。
5. **必须保留的必要文案**：
   - 高危/不可逆 `ConfirmDialog.description`：删除对象（完整 UID/名称）、不可逆范围、是否保留本地数据/授权/其他记录；不重复标题；
   - 可操作错误态、禁用态与只读原因：一短句直陈失败/禁用原因 + 下一步动作（如「代理离线，当前只读」），不写说教；
   - 真实数据与状态元信息：时间戳、版本号、计数、已垫/当次水位、进度阶段与必要极简输入格式占位。

**正反对照示例**：

| 反例（禁止） | 正例（允许/推荐） |
| --- | --- |
| 页头标题「游戏管理」+ 副标题「在这里管理你的游戏目录、更新与校验」 | 只保留标题「游戏管理」与页面操作/内容 |
| 开关下方「开启后将自动记录本机游戏运行时长（自动扣除系统休眠），独立于 UID 数据空间。」 | 标签「游玩时间」+ 真实时长指标；空态仅「启动游戏后自动记录。」 |
| 「数据按 UID 隔离存储，不随 UID 切换；图片按需懒加载，离线显示占位。」 | 直接展示当前 UID、数量/状态与真实采集时间，不写实现原理 |
| 空态「下一步：前往账号管理创建或选择 UID 并返回本页导入……」 | 标题「尚未选择游戏 UID」+ 主按钮「前往账号管理」 |
| 确认弹窗正文「确认要删除吗？点击确认后将执行删除操作。」 | 「确认删除 UID 123456789 的历史记录？」+「将清除该 UID 在本机保存的祈愿、成就等；其他 UID 记录与米游社授权会保留。」 |

- **术语一致**：严格遵守 [GLOSSARY.md](GLOSSARY.md) 规范名称（如区分「米哈游账号」与「游戏角色」、「社区签到」与「游戏签到」、「内置抓包」与「游戏内代理」、「背包快照文件」），严禁出现其 `_Avoid_` 排除词；导航项、页面标题与空态统一使用「已拥有角色」，涉及账号与角色时分行展示「米哈游账号」与「游戏角色 / 游戏 UID」，不混写。
- **技术词零泄露**：界面面向普通玩家，只陈述可感知的状态与动作；严禁出现 `GOOD`（含「GOOD 文件」「GOOD v3」等组合）、`GUID`、`goodKey`、`内部 ID`、`SQLite`、`DPAPI`、`按需懒加载`、`已缓存图片`、`离线占位`、`普通启动`、`补签`、`保底上限` 等开发/内部实现或已废除词汇。上述禁词由 [App.test.tsx](App.test.tsx) 与 `scripts/check-static.ps1` 在 `ui/` TSX 文案、桥接用户文案与测试中自动校验。
- **按钮动词化与确认弹窗结构**：
  - 按钮直接陈述动作对象（如「删除」「导入背包快照」「检查更新」），不写冗余「确认删除」；需要文件选择或二次输入时可配 `…`，弹窗内取消按钮统一写「取消」；
  - 确认弹窗标题以问句具名操作对象（如「确认删除 UID 123456789 的历史记录？」），正文只交代影响范围、不可逆后果与是否自动备份，不重复标题。
- **标点与措辞**：中文完整说明句使用全角标点（`。`、`，`、`：`、`？`），按钮、徽章、表头与短键值标签不加句号；不使用「操作成功」「请您」等客套话或空泛感叹号。
- **数字、时间与截断格式**：
  - 日期时间统一采用 `YYYY-MM-DD HH:mm`（带时区或基准时区时标注 `+08:00` / `UTC+8`），时长写成「X 小时 Y 分」；大数按语境千分位分隔或带中文单位；中文与英文/数字之间原则留半角空格（如 `UID 123456789`、`第 1/3 页`）；
  - 表格或卡片内允许截断的长路径/长名称必须加 `.min_w(px(0.0))` 防止撑破，关键截断文本按需通过 `styled_tooltip` 展示全文。

### 5. 图片/头像、数据可视化与系统通知

- **图片与头像**：角色/物品头像保持固定宽高比容器避免加载抖动；圆形头像或徽标仅在 `ui/design/components/`（经 `ui/design/components.tsx` barrel 导出）的共享原语中封装；图片未下载或离线加载失败时显示中性底色/通用 SVG 占位，严禁向玩家展示「离线占位」「按需懒加载」等内部说明。
- **数据可视化边界**：祈愿分布条按有利/中段/高水位固定消费 `METER_GOOD_FILL` / `METER_MID_FILL` / `METER_HIGH_FILL`；合辑/分组配色按索引顺序消费 `CATEGORY_PALETTE` 并配 `SOLID_BADGE_INK`，不得与星级稀有度色（`RARITY_*`）混用。
- **Windows 系统通知（[ADR 0008](docs/adr/0008-role-data-notifications.md)）**：仅在用户开启角色实时便签提醒时触发，文案直陈角色与当前阈值/状态（如洞天宝钱/树脂/探索派遣提醒），同事件周期内去重防刷屏，禁止发送广告、引导评分或非必要重复提示。

---

## 07 动效频率闸门、时长准则与 Motion Inventory

Genshin-Go 作为高密度桌面工具（`Operate` 模式），动效的唯一职责是解释状态变化、确立触发源关系或衔接结构突变，严禁在高频路径增加感知延迟。完整决策树与审查标准见 [motion-gate.md](.agents/skills/nsh-design-guides/references/motion-gate.md)。

### 1. 动效频率闸门

| 触发类型 / 使用频率 | 桌面工作台典型场景 | 闸门判定与预算 |
|---|---|---|
| **键盘触发** | `Tab` / `Shift+Tab` 焦点移动、`Enter` / `Esc`、快捷键 | **0ms（严禁动效）** |
| **高频（100+ 次/天）** | 左侧主导航切换、一级下划线页签、筛选芯片、数据表排序/选择、设置页签切换、页面路由切换 | **0ms（即时切换）** |
| **功能性数据** | 祈愿记录表、成就完成数、游玩时长条刷新与滚入复用行 | **0ms（不播放入场/刷新重播）** |
| **中频（数十次/天）** | 按钮与列表行悬停浅底、按压微缩、开关切换 | **≤ 160ms** 克制微反馈（只动色彩洗白或 `scale(0.97)`） |
| **偶发浮层与布局变化** | 高危 `ConfirmDialog`、触发源 Popover/Tooltip、Toast、用户主动收起侧栏 | **150–250ms**（弹窗/抽屉/Toast 例外上限 `350ms`，绝不超过 `400ms`，退场快于进场） |
| **罕见 / 首次时刻** | 首次初始化引导、关键完成里程碑反馈 | 可克制点缀，仍遵守时长上限与 `reduce_motion()` |

### 2. 时长、缓动与物理硬约束

- **常量单一事实来源**：全部时长、缓动曲线、弹簧与几何偏移统一定义在 [ui/design/motion.ts](ui/design/motion.ts)（`MOTION_*`、`EASE_OUT_STRONG` / `EASE_OUT_SOFT` / `EASE_IN_OUT`、`SPRING_DISCLOSURE`、`SPRING_DRAG_SETTLE` 等），具体数值以该文件为准，业务与共享原语不再写散落字面量。
- **硬红线**：禁用 `ease-in`、`scale(0)`、`box-shadow` / `drop-shadow` 与 `transition: all`；浮层统一从 `scale(0.96) + opacity: 0` 起步；只动画 `opacity`、`transform` 与颜色令牌（明确用户操作驱动的布局折叠/重排除外）；退出必须快于进入，常规 UI `< 300ms`，例外上限 `400ms`，全部动效响应 `reduceMotion()` 并退化为 `0ms` 即时切换。参数、缓动曲线与审查清单见 `motion.ts` 与 [motion-gate.md](.agents/skills/nsh-design-guides/references/motion-gate.md)。

### 3. 工作台基线 Motion Inventory

新增或改版包含动效/浮层的页面前，须先通过 §07.1 频率闸门并在对应 Spec/交付记录登记条目，完成时在真实窗口与 `reduce_motion()` 下逐行核验。各交互的最终实现与参数（时长、缓动、位移、弹簧、退场）以 [ui/design/motion.ts](ui/design/motion.ts)、共享原语/页面源码与 [motion-gate.md](.agents/skills/nsh-design-guides/references/motion-gate.md) 为准，本节不再复制实现参数表。

---

## 应用图标

- **使用版本**：`agy-final-1`，老板于 2026-12-10 选定（agy 生成）。设计为紫蓝渐变圆角底 + 金色星环 + 白发蓝眼吉祥物，不重绘、不裁剪星环。
- **权威源**：`docs/design/icons/app-icon-source.png` 是唯一权威设计源图（1024×1024 原图归档）；`docs/design/icons/app-icon-master.png`（683×683）是处理后母版；`docs/design/icons/app-icon.ico` 与 `app-icon-16.png`、`app-icon-24.png`、`app-icon-32.png`、`app-icon-48.png`、`app-icon-64.png`、`app-icon-128.png`、`app-icon-256.png` 是导出物，禁止手工编辑，改设计替换源图后重新导出。文件构成、处理方式与导出命令见 [docs/design/icons/README.md](docs/design/icons/README.md)。
- **导出规则**：紧裁紫色圆角底至方框（不裁星环）；圆角外必须透明，不得带深色展示底或白底（避免黑角/白角）；边缘去混色并外延透明区前景色，缩放后不得有深色描边；ico 至少含 16 / 24 / 32 / 48 / 64 / 128 / 256。全部由 `docs/design/icons/export-icons.ps1` 从源图自动生成。
- **接入位置**：开发运行与打包 exe 图标均由 `nsh.json` 的 `"icon"`（指向 `app-icon-master.png`）驱动；仓库不再保留独立 Rust `main.rs` 入口。
- **换图标同步清单**：替换 `app-icon-source.png` → 运行 `export-icons.ps1` → 确认 `nsh.json` 的 `"icon"` 仍指向母版 → 重新打包并确认产物 exe 带图标（PowerShell `[System.Drawing.Icon]::ExtractAssociatedIcon`）→ 更新本节与 `docs/design/icons/README.md` 的版本与日期。
