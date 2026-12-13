# Genshin-Go 桌面工作台 UI/UX 规范（DESIGN.md）

本文件是 Genshin-Go 桌面工作台唯一权威的跨页 UI/UX 规范，直接对齐设计系统 crate [genshin-go-ui](crates/ui/README.md) 与静态门禁（[scripts/check-static.ps1](scripts/check-static.ps1)）。

## 权威来源与冲突仲裁

发生冲突时按以下优先级裁决：

1. **页面结构、信息层级与交互状态**：以权威设计稿 [docs/genshin-go.fig](docs/genshin-go.fig) 为准（通过 `figcraft` 查看与维护）。
2. **跨页设计令牌、桌面排版网格与 UX 交互契约**：以本文档 `DESIGN.md` 与纯 UI 设计系统 [crates/ui](crates/ui/README.md) 为准。
3. **业务术语与玩家可见用语**：以 [GLOSSARY.md](GLOSSARY.md) 为准（严格使用规范名称，禁止其 `_Avoid_` 排除词）。
4. **NSH 组件实现、动效频率闸门与完成验收清单**：唯一 UI 技能 [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md)（及其 [motion-gate.md](.agents/skills/nsh-design-guides/references/motion-gate.md)）配合纯 Rust 框架技能 [nsh](.agents/skills/nsh/SKILL.md) 执行，并与 [scripts/check-static.ps1](scripts/check-static.ps1) 零豁免门禁保持一致。

---

## 01 基准参数与设计原则

**设计基调**：白纸终端风格（浅色纸白配近黑字与极简发丝边；深色冷石板蓝配柔和冰白字与终端绿），像排版清晰的桌面工具而非炫彩营销页。

| 参数 | 目标值 | 说明 |
|---|---|---|
| `THEME` | `light` + `dark` | 双主题均必须完整可用，以 `nsh_core::prelude::dark()` 为单源状态 |
| `DENSITY` | `compact` | 紧凑信息密度，服务多模块数据浏览与管理 |
| `GRID` | `4px` | 所有容器间距与内边距按 `4px` 网格步进（`0 / 1 / 2px` 仅用于边线与细件微调） |
| `ELEVATION` | 纯平 + `1px` 发丝边 | 不使用 `drop-shadow` 表达高度，靠 `PAPER` / `SURFACE` / `CARD` 明度差与 `1px BORDER` 区分层级 |
| `RADIUS` | 封顶 `6px` | 卡片、矩形按钮、输入框与弹窗一律 ≤ `6px` |

---

## 02 双主题语义令牌

所有工作台页面必须消费 [crates/ui/src/tokens.rs](crates/ui/src/tokens.rs) 导出的语义令牌（可通过 `genshin_go_ui::tokens` 或 `crate::launcher` 过渡重导出访问）。**严禁在业务组件内新增局部 `AdaptiveColor::rgb(...)`、严禁调用 NSH 默认 `theme()`、严禁在正文或主按钮使用纯黑 `#000000` / `black()`。**

### 核心中性色与表面色板

| 令牌名 | 浅色 Hex | 深色 Hex | 角色与用途 |
|---|---|---|---|
| `PAPER` | `#fafbfa` | `#101720` | 主工作区默认画布底色 |
| `SURFACE` | `#fafbfa` | `#151f29` | 顶栏与左侧导航栏底色（比深色页底亮一档） |
| `CARD` | `#ffffff` | `#17232d` | 卡片、输入框、次按钮与浮层面板底色 |
| `CONTROL` | `#f1f3f2` | `#1b2733` | 轻控件底、分段控件轨道、进度条底轨、中性徽章底 |
| `TABLE_HEADER` | `#f7f8f7` | `#1b2733` | 表头与结构化列表头底色 |
| `NAV_HOVER_BG` | `#f3f5f4` | `#1a2530` | 导航项与图标按钮悬停态底色 |
| `BORDER` | `#eaedeb` | `#304452` | 全仓唯一 `1px` 发丝边框与分隔线色 |
| `DIALOG_BACKDROP` | `#171717` | `#000000` | **仅限**全屏模态遮罩使用（禁止用于文本或常规容器） |
| `DIALOG_SURFACE` | `#ffffff` | `#1b2733` | 预留的弹窗面板底色；当前 `confirm_dialog` 实际使用 `CARD`，新弹窗统一前须先在 `crates/ui` 收口为单一取值 |

### 文字与提示层级

| 令牌名 | 浅色 Hex | 深色 Hex | 角色与用途 |
|---|---|---|---|
| `INK` | `#171717` | `#e6f0f5` | 页面主标题、卡片标题、重点字段值、常规标签文字 |
| `BODY_INK` | `#4d4d4d` | `#b9c8d2` | 大段正文、卡片描述与次级可读内容 |
| `MUTED_INK` | `#666666` | `#a6b8c6` | 页头副标题、标签名、时间戳、禁用提示与次要说明 |
| `TOOLTIP_BG` | `#171717` | `#ebebeb` | 悬停提示框反转底色 |
| `TOOLTIP_INK` | `#fafafa` | `#171717` | 悬停提示框文字色 |

### 交互、强调与危险语义色

| 令牌名 | 浅色 Hex | 深色 Hex | 角色与用途 |
|---|---|---|---|
| `PRIMARY_BG` | `#171717` | `#e8eef0` | 主操作按钮实心填充（浅色近黑，深色亮石板白） |
| `PRIMARY_INK` | `#ffffff` | `#101720` | 主操作按钮文字色 |
| `ACCENT` | `#297a3a` | `#83dfc3` | 终端绿：页签底部指示条、开关开启轨、进度条、确认成功态（不用于侧栏/列表的选中竖条） |
| `NAV_ACTIVE_BG` | `#e4efe9` | `#1b332e` | 导航选中态与选中态浅底 |
| `NAV_ACTIVE_INK` | `#297a3a` | `#83dfc3` | 导航选中态与选中按钮文字/图标色 |
| `DANGER_BG` | `#faeceb` | `#3d2225` | 危险提示条/错误卡片浅底 |
| `DANGER_BORDER` | `#d8a2a0` | `#70454a` | 危险区域边框 |
| `DANGER_INK` | `#b83c36` | `#f29b95` | 危险提示文本与轻量危险操作文字 |
| `DANGER_SOLID_BG` | `#b83c36` | `#a3453f` | 二次确认弹窗中的不可逆删除主按钮底色 |
| `DANGER_SOLID_INK` | `#fff0ee` | `#fff0ee` | 实心危险按钮文字色 |

- **键盘焦点环**：[crates/ui/src/tokens.rs](crates/ui/src/tokens.rs) 定义的 `FOCUS_RING`（`#297a3a` / `#83dfc3`）由 [crates/ui/src/keyboard.rs](crates/ui/src/keyboard.rs) 焦点注册器统一绘制 `2px` 环与 `1px` 偏移，业务页不另起焦点环颜色。
- **限定业务语义色**：以下领域专用色（风险警示 `WARNING_*`、星级稀有度 `RARITY_*`、抽数分段填充 `METER_*_FILL`、正负状态徽章 `POSITIVE_BADGE_*` / `NEGATIVE_BADGE_*`、成就高亮与合辑色板 `INFO_BADGE_*` / `HIGHLIGHT_BADGE_*` / `CATEGORY_PALETTE`、细格与进度轨 `SUBTLE_CELL_*` / `PROGRESS_TRACK`）已**全量收拢**到 [crates/ui/src/tokens.rs](crates/ui/src/tokens.rs)，不得在业务模块另行声明 `AdaptiveColor::rgb(...)` 或挪作一般装饰色。

---

## 03 字体与 7 档桌面字号阶梯

工作台字号全仓严格收口为以下 **7 档白名单**，所有非测试代码均通过 `scripts/check-static.ps1` 零豁免校验（禁止出现白名单之外的裸像素字号）：

| 档位 | 字号 | 推荐字重 | 典型用途 |
|---|---|---|---|
| `page-title` | `30px` | `Regular (400)` | 页面顶部唯一主标题（`panel_with_actions`） |
| `detail-title` | `20px` | `Bold / SemiBold` | 详情主卡名称、子分类主标题 |
| `card-heading` | `16px` | `SemiBold (600)` | 卡片与区块标题（`card_heading`）、确认弹窗标题（`confirm_dialog`） |
| `control-body` | `14px` | `Regular / SemiBold` | 主按钮、次按钮、顶栏品牌词标、侧栏导航项、页签文字、常规正文 |
| `compact-body` | `13px` | `Regular (400)` | 页头副标题、卡片描述、键值行（`property_line`）、表单标签与次级说明 |
| `label-meta` | `12px` | `Regular / SemiBold` | 状态条标签（`status_strip`）、徽章（`quiet_badge`）、Tooltip、表格表头与日志/元信息 |
| `eyebrow` | `11px` | `Regular / SemiBold` | 紧凑眉标、角标、次级微标签 |

**排版刚性规则**：

1. **中文禁止负字距**：中文标题与标签不得使用负 `letter-spacing`。
2. **等宽数字对齐**：UID、版本号、祈愿抽数、时间、时长、文件大小与数量统计必须链式调用 `.tabular_nums()`，避免数字变化导致列宽抖动。
3. **文本颜色不染色**：除错误（`DANGER_INK`）、成功/强调（`ACCENT`）与限定业务语义外，正文只在 `INK` / `BODY_INK` / `MUTED_INK` 三档内选色。

---

## 04 圆角、间距网格与响应式断点

### 圆角标尺（仅 3 档）

| 类别 | 值 | 适用范围 |
|---|---|---|
| 细件指示条 | `2px` | 页签底部分割指示条、极小进度微件（**不用于**侧栏或列表的选中竖条，见下文「选中态表达」） |
| 标准容器 | `6px` | 卡片、主/次按钮、输入框、开关控件轨道、弹窗面板、警示条（**严禁 > 6px**） |
| 胶囊 | `rounded_full()` | **仅限**开关控件（`toggle_switch`）、轻量状态徽章（`quiet_badge`）、线性进度条轨道与圆点头像/徽标（由共享原语统一封装，禁止业务页随意滥用） |

### 选中态表达

- 侧栏导航项、列表行、可选卡片的选中态**只通过选项自身表面**表达：`NAV_ACTIVE_BG` 选中底 + `NAV_ACTIVE_INK` 文字/图标（可加粗）。
- **禁止**用前缘竖条、左侧色块或单侧边框（`border-l` 一类）标示选中：它破坏选项的圆角轮廓，并在已按文字对齐的列上多出一条竞争边线。
- 选中态必须同时声明 `AccessibilityState.selected`（导航项另加 `current: Page`），不能只靠颜色传达。

### 4px 间距网格

- 所有 `.p()`、`.px()`、`.py()`、`.gap()` 必须使用 `4` 的倍数（`4 / 8 / 12 / 16 / 20 / 24 / 28px` 等）。
- `0 / 1 / 2px` 仅允许用于 `1px` 发丝边/分隔线或分段控件/微标签的 `2px` 紧凑内边距。
- 常用标准节奏：页面内边距宽窗 `28px` / 窄窗 `12px`，区块间距 `12–16px`（`gap_3` / `gap_4`），卡片内边距 `16px`（`p(px(16.0))`），按钮内边距横向 `16px` / 纵向 `8px`。

### 响应式断点与防溢出

以 [crates/ui/src/spacing.rs](crates/ui/src/spacing.rs) 为唯一常量源、[crates/workbench/src/launcher.rs](crates/workbench/src/launcher.rs) 的 `WorkbenchAppearance` 为断点调度器：

| 常量 | 阈值 | 行为 |
|---|---|---|
| `SIDEBAR_EXPANDED_WIDTH` / `SIDEBAR_COLLAPSED_WIDTH` | `212px` / `72px` | 侧栏展开与仅图标收起态宽度 |
| `NARROW_CONTENT_WIDTH` | `560px` | 内容区宽度低于 `560px` 触发窄窗布局（页边距降为 `12px`，多栏切换为单栏或堆叠） |
| `OVERVIEW_ONE_COLUMN_WIDTH` / `OVERVIEW_TWO_COLUMN_WIDTH` | `480px` / `800px` | 总览卡片网格列数按内容区宽度在 `1 / 2 / 4` 列间切换 |
| `TIGHT_CONTENT_WIDTH`（紧凑极限宽度） | `280px` | 极窄内容区保护阈值 |

**防溢出强制写法**：所有弹性子容器（`flex_1` / `flex_row` 内文本或包裹容器）必须显式补 `.min_w(px(0.0))` 或 `.flex_wrap()`，确保在 `760×600` 窄窗与 `1040×720` 标准窗下均零水平越界。

---

## 05 页面骨架、`crates/ui` 组件边界与 NSH 0.9.0 适配

### 分层契约（借鉴 `nsh-shadcn` 行为与表现分离边界）

```text
nsh-core / nsh-base (行为、焦点、键盘、弹窗生命周期、无障碍原语)
        │
        ▼  仅在下方封装视觉表现，禁止业务/系统/存储依赖
crates/ui (`genshin-go-ui`，对应 NSH `src/ui/` 层)
  ├── tokens.rs      唯一双主题 AdaptiveColor 语义色板与 Tone 映射
  ├── spacing.rs     4px 网格步进、≤ 6px 圆角上限与响应式断点常量
  ├── typography.rs  7 档桌面字号白名单与排版原语（含 .tabular_nums()）
  ├── keyboard.rs    全局焦点管理器、register_button* / register_input 与 with_modal_scope
  ├── components.rs  工作台共享按钮、卡片、状态条、分段控件、开关、confirm_dialog、徽章等
  └── tests.rs       双主题前景/背景取值互异、共享组件宽窄视口边界与弹窗键盘行为单元测试（尚无 WCAG 对比度计算）
        │
        ▼  业务页只组合语义原语与页面状态，缺失变体先扩 crates/ui
crates/workbench (页面装配、视图模型与业务状态；零裸颜色/零裸 .on_press/零 rounded_full)
```

### `crates/ui` API 约定

- **构造器与强类型 Props**：共享组件通过构造器与配置 struct（如 `confirm_dialog` + `ConfirmDialogProps`、`alert_banner(Tone, ...)`、`toggle_switch`）暴露语义变体与状态，不向业务层透传裸 `AdaptiveColor` 或裸圆角数值。
- **扩展而非页内重塑**：遇到新变体或新徽章/进度样式时，先在 `crates/ui` 增加语义令牌与原语并补充 `crates/ui/src/tests.rs` 单测，再供 `crates/workbench` 调用，禁止在业务页临时拼装样式覆盖。
- **字号原语**：统一使用 [crates/ui/src/typography.rs](crates/ui/src/typography.rs) 导出的 `page_title`、`detail_title`、`card_heading`、`body_text`、`muted_text`、`meta_text`、`eyebrow_text`、`tabular_value`。

### NSH 0.9.0 已知框架边界与适配规则

| 框架行为 | 本仓强制适配规则 |
|---|---|
| NSH 默认正文为 `14pt`，且无全局 `* { border-color }` 样式继承 | 所有文本显式走 `typography.rs` 7 档原语；所有边线显式传入 `BORDER` |
| Flex 子项默认 `flex-shrink: 0`（Yoga 语义），横向行内长文本易撑破 | `flex_1` / `flex_row` 内文本或弹性容器必须显式加 `.min_w(px(0.0))` 或 `.flex_wrap()` |
| 无 `[&_svg]`、`peer-*`、`has-*` 等 CSS 后代/兄弟选择器 | 子元素图标、选中/禁用态通过组件构造器参数、Props 或共享状态驱动 |
| `nsh-base` 触发槽位自带按压与焦点状态 | 勿在弹出触发槽内部再嵌按钮组件，避免吞掉按压或态样式不触发 |
| `input()` 放入订阅 `SignalEquals::Never` 的 `dynamic` 会在输入时重建丢字 | `input()` 必须稳定挂载，显隐切换用 `computed` + `Styled::hidden` |
| NSH 默认 `theme()` 与本项目白纸/冷石板双主题色板不同 | 全仓零豁免禁止 `theme()`，统一消费 `genshin_go_ui::tokens` + `nsh_core::prelude::dark()` |

### 权威复用原语目录

所有一级页面共享同一外壳与原语，禁止另起炉灶拼接顶栏/页头或重复造轮子：

| 语义角色 | 权威原语（除注明外均在 [crates/ui/src/components.rs](crates/ui/src/components.rs)） | 使用约束 |
|---|---|---|
| 一级页面容器 | `panel` / `panel_with_actions`（**例外**：位于 [crates/workbench/src/launcher/sidebar.rs](crates/workbench/src/launcher/sidebar.rs)，`pub(super)`） | 唯一页头（`30px` 标题 + `13px` 副标题 + 可选右侧操作）与自适应 `Scroll` 内容区；已知欠账：页头仍用裸 `px(30.0)` / `px(13.0)`，待改用 `page_title` / `muted_text` 并下沉 `crates/ui` |
| 主操作按钮 | `primary_button` / `primary_button_style` | **同一视口/同一决策组最多 1 个**；必须有明确首选推进意义 |
| 次操作按钮 | `button` / `secondary_button_style` | 辅助动作、取消、切换与跳转统一使用次按钮 |
| 危险确认按钮 | `danger_button` / `danger_button_style` | 不可逆删除/移除确认的主危险操作 |
| 高危确认弹窗 | `confirm_dialog` + `ConfirmDialogProps` | 自动挂载 `with_modal_scope`、`Enter`/`Esc` 默认取消、焦点归还触发控件 |
| 分段单选切换 | `segmented_control` + `segment_button` | 互斥选项（如主题、侧栏、缓存上限）禁止并排放两个 `primary_button` |
| 常规卡片与空态 | `card_surface` / `empty_state` + `card_heading` | 自动应用 `CARD` + `1px BORDER` + `6px` 圆角 + `16px` 内边距；空态带原因与单一 CTA |
| 警示横幅与表单行 | `alert_banner(Tone, ...)` / `field_row` / `styled_input` | 统一承载成功/警告/错误反馈与稳定焦点输入框 |
| 页内状态条 | `status_strip` / `status_strip_with_id` | 展示当前 UID、数据来源、采集时间与条目数量；**同一信息不在页面正文中重复堆叠第二条状态行** |
| 键值展示行 | `property_line` | 固定 `96px` 标签列（`MUTED_INK`）+ 自适应值列（`INK`） |
| 轻量状态徽章与进度原语 | `quiet_badge` / `tone_badge` / `reactive_tone_badge` / `pill_badge` / `status_dot` / `progress_bar` | 胶囊圆角与线性进度条统一封装于 `crates/ui`，业务页禁止直接调用 `.rounded_full()` |
| 分隔线 | `hairline` | `1px` `BORDER` 水平分隔 |
| 开关与选中态 | `toggle_switch` / `selectable_button` | 内置焦点注册与无障碍状态 |

---

## 06 UX 交互与体验契约

### 1. 五态完备矩阵

凡数据驱动页面或异步交互区域，设计、规格与实现必须显式定义以下五态（不适用某态时须在规格中说明原因）：

| 状态 | 必须满足的体验契约 | 禁止行为 |
|---|---|---|
| **空态（Empty）** | 清晰说明前置条件缺失或记录为空的原因，给出**唯一主引导 CTA**（如未选 UID 时提示「尚未选择游戏 UID」并引导「前往角色资料」） | 禁止渲染残缺表格、空骨架或伪造 `0` 数据 |
| **加载 / 进行中（Loading / Busy）** | 明确提示当前阶段与进度；禁用同一任务的重复触发按钮；耗时操作提供安全的**取消**或**跳过**出口 | 禁止静默无反馈卡死或允许连点重入 |
| **正常态（Populated）** | 核心状态与主任务置顶，同页最多 1 个主按钮；次要明细下沉至列表或详情视图 | 禁止同一页面堆砌重复状态条或过度嵌套卡片 |
| **部分成功 / 离线降级（Partial / Degraded）** | 保留已成功的数据与可用功能；用非阻塞提示条说明缺失项或离线回退原因，并提供手动重试/检查入口 | 禁止因单条元数据/图片缺失整页报错阻塞 |
| **错误态（Error）** | 使用玩家可理解的中文说明失败原因与下一步可行操作（重试、重新授权、更改目录等），保留用户已有有效状态 | 禁止静默吞错（`let _ =`）或向玩家裸抛底层堆栈/内部键名 |

### 2. 高危与不可逆操作合同

删除本地历史记录、移除账号授权、清空游玩时间、批量变更成就状态、启用插件注入等高危或不可逆操作必须遵守：

1. **二次确认**：必须弹出独立确认浮层（优先复用 `genshin_go_ui::components::confirm_dialog`，涉及不可逆数据清理时要求展示确认对象如完整 UID 或明确范围）。
2. **模态焦点隔离**：必须包裹在 `genshin_go_ui::keyboard::with_modal_scope` 中，使 `Tab` / `Shift+Tab` 仅在弹窗内循环。
3. **安全键盘默认**：弹窗打开后默认焦点与 `Enter` 行为指向**安全项（「取消」）**，不可误触确认；`Esc` 必须安全关闭弹窗；关闭后通过保存的 `FocusHandle` 焦点归还触发按钮。
4. **语义着色**：不可逆确认按钮使用 `DANGER_SOLID_BG` / `DANGER_SOLID_INK`（或警告区使用 `DANGER_*`），不得伪装成常规主操作或终端绿。

### 3. 键盘与无障碍合同

- **禁止裸点击**：业务组件中所有可点击元素**必须**通过 `genshin_go_ui::keyboard::register_button` / `register_button_with_handle`（或调用已封装注册的 `genshin_go_ui::components` 按钮原语）挂载事件，禁止在业务代码中直接写 `.on_press(...)` 绕过键盘焦点系统。
- **输入框稳定挂载**：遵循 [CODING_STANDARDS.md](CODING_STANDARDS.md) 规定，通过 `genshin_go_ui::keyboard::register_input`（或 `styled_input()`）注册并将 `input()` 挂载在稳定节点上（显隐切换用 `computed` + `Styled::hidden`，不放进订阅 `SignalEquals::Never` 的 `dynamic`）。
- **语义与标签**：声明正确的 `AccessibilityRole`（`Button` / `Switch` / `Tab` / `Tablist`）与 `AccessibilityState`（`selected` / `checked` / `expanded`）；**所有纯图标按钮必须同时提供可读 `.label(...)` 与 `.tooltip(...)`**。

### 4. 玩家文案合同

- **术语一致**：严格遵守 [GLOSSARY.md](GLOSSARY.md) 规范名称（如区分「米哈游账号」与「游戏角色」、「社区签到」与「游戏签到」、「内置抓包」与「游戏内代理」），严禁出现其 `_Avoid_` 排除词。
- **技术词零泄露**：界面面向普通玩家，只陈述可感知的状态与动作；严禁出现 `GOOD`（含「GOOD 文件」「GOOD v3」等任何组合）、`goodKey`、`内部 ID`、`SQLite`、`DPAPI`、`按需懒加载`、`已缓存图片`、`离线占位` 等开发/内部实现词汇。第三方扫描工具导出的背包 JSON 在界面上统一称「背包导出文件」（见 [GLOSSARY.md](GLOSSARY.md)）。
- **黑名单同步**：上述禁词以 [crates/workbench/src/launcher/tests.rs](crates/workbench/src/launcher/tests.rs) 的 `FORBIDDEN_PLAYER_JARGON`（子串匹配）为自动校验源，增删禁词时同步修改本节与该常量。

---

## 07 动效频率闸门、时长准则与 Motion Inventory

Genshin-Go 作为高密度桌面工具（`Operate` 模式），动效的唯一职责是解释状态变化、确立触发源关系或衔接结构突变，严禁在高频路径增加感知延迟。完整决策树与审查标准见 [motion-gate.md](.agents/skills/nsh-design-guides/references/motion-gate.md)。

> **现状说明**：截至本次修订，`crates/` 与 `apps/` 尚未实现任何非 `0ms` 动效（无 `transition` / `LayoutAnimation` / `reduce_motion()` 调用，Tooltip 仅有 `150ms` 出现延迟），全部状态为即时切换。下文 Motion Inventory 中非 `0ms` 的行是**目标态**，实现时须按表落地并补齐 `reduce_motion()` 回退；评审不得把未实现的行当作已验收。

### 1. 动效频率闸门

| 触发类型 / 使用频率 | 桌面工作台典型场景 | 闸门判定与预算 |
|---|---|---|
| **键盘触发** | `Tab` / `Shift+Tab` 焦点移动、`Enter` / `Esc`、快捷键 | **0ms（严禁动效）** |
| **高频（100+ 次/天）** | 左侧主导航切换、设置页签切换、页面路由切换、列表筛选 | **0ms（即时切换）** |
| **功能性数据** | 祈愿记录表、成就完成数、游玩时长条刷新与滚入复用行 | **0ms（不播放入场/刷新重播）** |
| **中频（数十次/天）** | 按钮与列表行悬停浅底、按压微缩、开关切换 | **≤ 160ms** 克制微反馈（只动色彩洗白或 `scale(0.97)`） |
| **偶发浮层与布局变化** | 高危 `confirm_dialog`、触发源 Popover/Tooltip、Toast、用户主动收起侧栏 | **150–250ms**（弹窗/抽屉/Toast 例外上限 `350ms`，最长 ≤ `400ms`，退场快于进场） |
| **罕见 / 首次时刻** | 首次初始化引导、关键完成里程碑反馈 | 可克制点缀，仍遵守时长上限与 `reduce_motion()` |

### 2. 时长、缓动与物理硬约束

- **常规 UI `< 300ms`**：按压反馈 `100–160ms`，Tooltip/小 Popover `125–200ms`（同组连续悬浮后续项跳过延迟与动画），下拉菜单 `150–220ms`，确认弹窗/抽屉 `200–350ms`（上限 `400ms`），退场必须快于进场（例：进 `200ms` / 出 `150ms`）。
- **禁用 `ease-in`**：进场与退场统一使用 `ease-out`（推荐强曲线 `cubic-bezier(0.23, 1, 0.32, 1)` 或软着陆 `cubic-bezier(0.22, 1, 0.36, 1)`）；同屏位移用 `ease-in-out`（`cubic-bezier(0.77, 0, 0.175, 1)`）；悬停着色用 `ease`；持续进度条用 `linear`。
- **物理真实与 GPU 通道**：禁用 `scale(0)`——浮层统一从 `scale(0.95) + opacity: 0` 起步；Popover 锚定触发源角落，居中弹窗保持居中；只动画 `opacity`、`transform` 与颜色令牌（侧栏折起等明确用户操作除外，可单次调用 `LayoutAnimation`）；动效状态必须在组件体创建一次，全局响应 `reduce_motion()`（全部退化为 `0ms` 即时切换）。

### 3. 工作台基线 Motion Inventory

新增或改版包含动效/浮层的页面前，须先在本表（或对应 Spec）登记条目并通过频率闸门；完成时在真实窗口与 `reduce_motion()` 下逐行核验：

| 交互 / 状态变化 | 频率 | 闸门判定 | NSH 实现与参数（含退场） | `reduce_motion()` | 现状 |
|---|---|---|---|---|---|
| 左侧主导航、页签与筛选切换 | 100+/天 | `0ms`（高频即时） | 无动效，直接切换 `NAV_ACTIVE_BG` 与内容视图 | 即时切换 | 已满足（0ms） |
| 键盘焦点移动、`Esc`/`Enter` 触发 | 键盘路径 | `0ms`（严禁动效） | 无动效，`FOCUS_RING` 即时绘制或关闭 | 即时切换 | 已满足（0ms） |
| 数据表格、祈愿与成就统计刷新 | 功能数据 | `0ms` | 无波浪重播或闪烁入场，数值变更直出 | 即时切换 | 已满足（0ms） |
| 按钮 / 导航项 / 列表行悬停 | 数十次/天 | `<= 120ms` 微反馈 | 背景过渡到 `NAV_HOVER_BG` / 微提亮（`<= 120ms ease`），不放大卡片 | 即时切换 | 未实现（当前即时切换） |
| 主/次/图标按钮按压反馈 | 数十次/天 | `120–160ms` | 整按钮 `scale(0.97)`（图标按钮 `0.95`），`150ms` 软着陆，仅在非键盘按压启用 | `scale(1.0)` 即时响应 | 未实现（当前即时切换） |
| 侧栏展开 ↔ 仅图标收起（`212 ↔ 72px`） | 偶发 | 仅用户手动触发时过渡 | 手动按钮触发单次 `LayoutAnimation`（`<= 200ms ease-in-out`）；视口断点自动折起保持 `0ms` | `0ms` 即时跳变 | 未实现（当前即时切换） |
| 高危确认弹窗（`confirm_dialog`） | 偶发 | `200ms` 进 / `150ms` 出 | 遮罩 `DIALOG_BACKDROP` 淡入 + 弹窗居中 `scale(0.95) -> 1.0` + `opacity`，强 `ease-out` | `0ms` 显隐 | 未实现（当前即时切换） |
| Tooltip / Popover / 菜单浮层 | 偶发 | `150ms` 进 / `120ms` 出 | 从触发源锚点 `scale(0.95)` + `4–8pt` 位移展开，强 `ease-out`；同组连续悬浮后续无延迟 | `0ms` 显隐 | 未实现动画（Tooltip 仅 150ms 延迟） |
| 长任务 / 抓取 / 下载进度反馈 | 持续状态 | 明确进度语义 | `progress_bar` 宽度按真实进度更新（`linear`）或简洁状态文案内联更新，不使用全屏闪烁动效 | 静态文本与确定条直显 | 静态宽度直显，无过渡动画 |

---

## 08 AI 编写、评审核验分工与验证闭环（Rules for Agents）

| 规则 | 要求（✓ DO / × DON'T） | 把关层级 |
|---|---|---|
| 颜色单源 | 只使用 [crates/ui/src/tokens.rs](crates/ui/src/tokens.rs) 语义令牌；禁止在业务文件中新建 `AdaptiveColor::rgb(...)`、禁止调用 `theme()`、禁止正文用纯黑 `#000000` / `black()` | `scripts/check-static.ps1` 自动门禁 |
| 间距与圆角 | 间距/内边距严格走 `4px` 网格（`0/1/2` 仅边线/微调）；容器圆角 ≤ `6px`；`rounded_full()` 仅限 `crates/ui` 共享原语 | `scripts/check-static.ps1` **部分自动**：只拦截字面量 `.p/.px/.py/.gap(px(N))`、`rounded(px(N))` 与 `.rounded_lg/xl/2xl`；闭包或常量形式（如 `.p(move \|\| px(..))`）、`.m*` / `.w` / `.h` / `gap_N()` 靠代码评审 |
| 选中态 | 选中只用 `NAV_ACTIVE_BG` / `NAV_ACTIVE_INK` 表面表达；禁止前缘竖条/单侧边框；声明 `selected` 无障碍状态 | 代码评审 + 截图审校 |
| 字号纪律 | 只使用 `30 / 20 / 16 / 14 / 13 / 12 / 11px` 7 档字号；数字与统计列加 `.tabular_nums()`；中文不用负字距 | `scripts/check-static.ps1`（仅字面量 `text_size(px(N))`；常量形式与 `tabular_nums`、字距靠代码评审） |
| 键盘与模态安全 | 所有按钮经 `genshin_go_ui::keyboard::register_button*` 注册；高危弹窗复用 `confirm_dialog` / `with_modal_scope`，`Enter`/`Esc` 默认取消并归还焦点 | `scripts/check-static.ps1`（`.on_press` 禁止）+ `genshin-go-ui` 单测 + `tests/.fixture/.windows/*.test.ts`（焦点归还目前仅此处覆盖） |
| 视口、双主题与文案 | 弹性节点加 `.min_w(px(0.0))`；覆盖 `1040×720` 宽窗与 `760×600` 窄窗 × 展开/收起侧栏 × 浅深主题；玩家文案无内部技术词 | `LayoutHarness::assert_page_ui_contract`（校验水平越界、`test_id` 唯一与禁词，主题只校验切换状态、不校验实际颜色）+ `App.test.tsx`；`.min_w(px(0.0))` 本身无静态门禁 |
| 动效与频率闸门 | 编码前更新 Motion Inventory 并过频率闸门；禁键盘/高频动画、禁 `ease-in`、禁 `scale(0)`、常规 `< 300ms`、尊重 `reduce_motion()` | [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md) 评审与清单检查 |
| UX 五态与视觉审校 | 单屏主按钮 ≤ 1；五态完整无假零值/无重复状态行；运行 `./scripts/capture-ui.ps1 -Page <page>` 导出真实渲染图并与 `docs/genshin-go.fig` 并排审校 | 人工 / 评审检查 + `./scripts/capture-ui.ps1` 视觉自检（脚本在空白临时数据目录 + 离线夹具下截图：依赖 UID 的页面呈现空态，离线夹具页呈现初始态，有数据正常态与错误态需手动构造） |

### 四步组件与页面核验闭环

每次涉及 `crates/ui` 或 `crates/workbench` 的界面改动，均须走完以下核验闭环（仅跑无头单测不能证明视觉排版正确）：

1. **静态门禁**：`./scripts/check-static.ps1`（零豁免拦截 `theme()`、裸 `AdaptiveColor::rgb`、字面量字号/间距/圆角越界、裸 `.on_press` 与文档断链）。
2. **设计系统单测**：`cargo test --locked -p genshin-go-ui`（验证双主题前景/背景取值互异、共享组件宽窄视口边界与安全弹窗焦点隔离；**不含** WCAG 对比度计算，对比度须在截图审校中人工确认）。
3. **页面布局契约**：`cargo test --locked -p genshin-go-workbench --lib`（通过 `LayoutHarness::assert_page_ui_contract` 校验宽窄双窗、双主题、玩家文案及 `test_id` 唯一性）。
4. **真机四视口截图与清单收口**：`./scripts/capture-ui.ps1 -Page <page>` 输出 `light-wide`、`dark-wide`、`dark-narrow`、`light-narrow` 四张截图（宽 `1040×720`、窄 `760×600`，均为展开侧栏；收起侧栏由第 3 步布局契约覆盖，涉及侧栏的改动须另行手动截图），对照 [docs/genshin-go.fig](docs/genshin-go.fig) 逐组执行 [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md) 的 `Accessibility checklist`、`Finishing checklist`、`Design review checklist` 与 `motion-gate` 检查。

---

## 应用图标

- **使用版本**：`agy-final-1`，老板于 2026-12-10 选定（agy 生成）。设计为紫蓝渐变圆角底 + 金色星环 + 白发蓝眼吉祥物，不重绘、不裁剪星环。
- **权威源**：`docs/design/icons/app-icon-source.png` 是唯一权威设计源图（1024×1024 原图归档）；`docs/design/icons/app-icon-master.png`（683×683）是处理后母版；`docs/design/icons/app-icon.ico` 与 `app-icon-16.png`、`app-icon-24.png`、`app-icon-32.png`、`app-icon-48.png`、`app-icon-64.png`、`app-icon-128.png`、`app-icon-256.png` 是导出物，禁止手工编辑，改设计替换源图后重新导出。文件构成、处理方式与导出命令见 [docs/design/icons/README.md](docs/design/icons/README.md)。
- **导出规则**：紧裁紫色圆角底至方框（不裁星环）；圆角外必须透明，不得带深色展示底或白底（避免黑角/白角）；边缘去混色并外延透明区前景色，缩放后不得有深色描边；ico 至少含 16 / 24 / 32 / 48 / 64 / 128 / 256。全部由 `docs/design/icons/export-icons.ps1` 从源图自动生成。
- **接入位置**：打包 exe 图标走 `nsh.json` 的 `"icon"`（指向 `app-icon-master.png`）；`cargo run` 开发构建的窗口/任务栏图标走 `apps/desktop/src/main.rs` 的 `AppOptions.icon`（指向 `app-icon.ico`）。
- **换图标同步清单**：替换 `app-icon-source.png` → 运行 `export-icons.ps1` → 确认 `nsh.json` 的 `"icon"` 仍指向母版（路径变化时同步修改；`main.rs` 按工作区布局查找 ico，仅当 ico 路径变化时同步）→ 重新打包并确认产物 exe 带图标（PowerShell `[System.Drawing.Icon]::ExtractAssociatedIcon`）→ 更新本节与 `docs/design/icons/README.md` 的版本与日期。
