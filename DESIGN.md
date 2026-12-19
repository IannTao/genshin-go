# Genshin-Go 桌面工作台 UI/UX 规范（DESIGN.md）

本文件是 Genshin-Go 桌面工作台唯一权威的跨页 UI/UX 规范，直接对齐设计系统 crate [genshin-go-ui](crates/ui/README.md) 与静态门禁（[scripts/check-static.ps1](scripts/check-static.ps1)）。

## 权威来源与冲突仲裁

发生冲突时按以下优先级裁决：

1. **页面结构、信息层级与交互状态**：以权威设计稿 [docs/genshin-go.fig](docs/genshin-go.fig) 为准（通过 `figcraft` 查看与维护）。
2. **跨页设计令牌、桌面排版网格与 UX 交互契约**：以本文档 `DESIGN.md` 与纯 UI 设计系统 [crates/ui](crates/ui/README.md) 为准。
3. **业务术语与玩家可见用语**：以 [GLOSSARY.md](GLOSSARY.md) 为准（严格使用规范名称，禁止其 `_Avoid_` 排除词）。
4. **NSH 组件实现、动效频率闸门与完成验收清单**：唯一 UI 规范与验收清单技能 [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md)（及其 [motion-gate.md](.agents/skills/nsh-design-guides/references/motion-gate.md)）配合纯 Rust 框架技能 [nsh](.agents/skills/nsh/SKILL.md) 执行，并与 [scripts/check-static.ps1](scripts/check-static.ps1) 零豁免门禁保持一致。设计方向探索、按需并排对比、真实截图视觉审计与只读评审交接按 [ui-design-workflow](.agents/skills/ui-design-workflow/SKILL.md) 执行；该 skill 不新增规范或数值，与之冲突时仍以本权威顺序与 `nsh-design-guides` 为准。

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
| `DIALOG_SURFACE` | `#ffffff` | `#1b2733` | 确认弹窗卡片面板底色（`confirm_dialog` 使用） |
| `CONTROL` | `#f1f3f2` | `#1b2733` | 轻控件底、分段控件轨道、中性徽章底 |
| `TABLE_HEADER` | `#f7f8f7` | `#1b2733` | 表头与结构化列表头底色 |
| `NAV_HOVER_BG` | `#f3f5f4` | `#1a2530` | 导航项与纯图标按钮悬停态底色 |
| `BORDER` | `#eaedeb` | `#304452` | 全仓唯一 `1px` 发丝边框与分隔线色 |
| `DIALOG_BACKDROP` | `#171717` | `#000000` | **仅限**全屏模态遮罩使用；运行期配合 `DIALOG_BACKDROP.opacity(0.45)`（对应设计稿 `#17171773` / `#00000073`），禁止用于文本或常规容器 |

### 文字与提示层级

| 令牌名 | 浅色 Hex | 深色 Hex | 角色与用途 |
|---|---|---|---|
| `INK` | `#171717` | `#e6f0f5` | 页面主标题、卡片标题、重点字段值、常规标签文字 |
| `BODY_INK` | `#4d4d4d` | `#b9c8d2` | 大段正文、卡片描述与次级可读内容 |
| `MUTED_INK` | `#666666` | `#a6b8c6` | 页头副标题、标签名、时间戳、次要说明 |
| `DISABLED_INK` | `#999999` | `#6f8494` | 禁用态控件文字色（与降透明度配合使用） |
| `TOOLTIP_BG` | `#171717` | `#ebebeb` | 悬停提示框反转底色 |
| `TOOLTIP_INK` | `#fafafa` | `#171717` | 悬停提示框文字色 |

### 交互、强调与危险语义色

| 令牌名 | 浅色 Hex | 深色 Hex | 角色与用途 |
|---|---|---|---|
| `PRIMARY_BG` | `#171717` | `#e8eef0` | 主操作按钮实心填充（浅色近黑，深色亮石板白） |
| `PRIMARY_INK` | `#ffffff` | `#101720` | 主操作按钮文字色 |
| `ACCENT` | `#297a3a` | `#83dfc3` | 终端绿：页签底部分割指示条、开关开启轨、进度条、确认成功态（不用于侧栏/列表的选中竖条） |
| `NAV_ACTIVE_BG` | `#e4efe9` | `#1b332e` | 导航选中态与选中态浅底 |
| `NAV_ACTIVE_INK` | `#297a3a` | `#83dfc3` | 导航选中态与选中按钮文字/图标色 |
| `DANGER_BG` | `#faeceb` | `#3d2225` | 危险提示条/错误卡片浅底 |
| `DANGER_BORDER` | `#d8a2a0` | `#70454a` | 危险区域边框 |
| `DANGER_INK` | `#b83c36` | `#f29b95` | 危险提示文本与轻量危险操作文字 |
| `DANGER_SOLID_BG` | `#b83c36` | `#a3453f` | 二次确认弹窗中的不可逆删除主按钮底色 |
| `DANGER_SOLID_INK` | `#fff0ee` | `#fff0ee` | 实心危险按钮文字色 |

- **键盘焦点环**：[crates/ui/src/tokens.rs](crates/ui/src/tokens.rs) 定义的 `FOCUS_RING`（`#297a3a` / `#83dfc3`）由 [crates/ui/src/keyboard.rs](crates/ui/src/keyboard.rs) 焦点注册器统一绘制 `2px` 环与 `1px` 偏移，业务页不另起焦点环颜色。

### 交互状态与禁用态令牌

| 令牌名 | 浅色 Hex | 深色 Hex | 适用场景 |
|---|---|---|---|
| `BUTTON_HOVER_BG` | `#f6f8f7` | `#1d2a36` | 次按钮悬停底色 |
| `BUTTON_PRESS_BG` | `#edf0ee` | `#22313e` | 次按钮、可点击卡片、纯图标按钮与可选项按压底色 |
| `PRIMARY_HOVER_BG` | `#2d2d2d` | `#f4f8fa` | 主操作按钮悬停底色 |
| `PRIMARY_PRESS_BG` | `#3b3b3b` | `#dfe8eb` | 主操作按钮按压底色 |
| `DANGER_HOVER_BG` | `#a8322d` | `#8f3a35` | 实心危险按钮悬停底色 |
| `DANGER_PRESS_BG` | `#922b27` | `#7a2f2b` | 实心危险按钮按压底色 |
| `CONTROL_HOVER_BG` | `#e8ecea` | `#22313e` | 分段控件选项与可筛选芯片悬停底色 |
| `CARD_HOVER_BG` | `#f7f9f8` | `#1c2a35` | 可点击卡片悬停底色 |

- **禁用态规则**：
  - 按钮与 `styled_input`：通过 `.disabled_style(|style| style.opacity(0.5))` 表现，并同步退出 `KeyboardFocus` 焦点环与点击响应；
  - 开关控件（`toggle_switch*`）：使用 `.disabled_style` 设置 `opacity(0.55)` + `DISABLED_INK`，并保留无障碍 `disabled: true`；
  - 禁止只改文字颜色而不禁用点击/焦点，或把不可交互原因留白（必要时在按钮旁或下方给出简短原因说明）。
- **表格行与列表行交互态**：悬停统一用 `NAV_HOVER_BG`（或卡片列表用 `CARD_HOVER_BG`）；选中态仅用 `NAV_ACTIVE_BG` + `NAV_ACTIVE_INK` 表面底色并声明 `AccessibilityState.selected`（禁止前缘竖条）；聚焦由 `register_button*` 统一绘制 `FOCUS_RING`。

### 控件组件与限定业务语义色完整表

以下领域与控件色已**全量收拢**到 [crates/ui/src/tokens.rs](crates/ui/src/tokens.rs)，不得在业务模块另行声明 `AdaptiveColor::rgb(...)` 或挪作一般装饰色：

| 分类 | 令牌名 | 浅色 Hex | 深色 Hex | 用途与约束 |
|---|---|---|---|---|
| 开关与轨道 | `SWITCH_OFF_TRACK` | `#89928d` | `#5c7182` | 开关关闭态轨道（满足 WCAG 1.4.11 ≥ 3:1） |
| 开关与轨道 | `SWITCH_ON_TRACK` | `#297a3a` | `#83dfc3` | 开关开启态轨道 |
| 开关与轨道 | `SWITCH_OFF_THUMB` | `#ffffff` | `#e6f0f5` | 开关关闭态滑块拇指 |
| 开关与轨道 | `SWITCH_ON_THUMB` | `#ffffff` | `#142821` | 开关开启态滑块拇指 |
| 开关与轨道 | `PROGRESS_TRACK` | `#eaedeb` | `#2a3a48` | `progress_bar` 未填充底轨 |
| 微件与对话单元 | `SUBTLE_BADGE_BG` | `#eef3f1` | `#243440` | `BadgeTone::Subtle` 低存在感徽章底 |
| 微件与对话单元 | `SUBTLE_CELL_BG` | `#f6faf7` | `#1f2b35` | 弹窗内选项细格底色 |
| 微件与对话单元 | `SUBTLE_CELL_BORDER` | `#dee7e1` | `#344652` | 弹窗内选项细格边框 |
| 微件与对话单元 | `SOLID_BADGE_INK` | `#ffffff` | `#111c18` | `CATEGORY_PALETTE` 与 `RARITY_*_SOLID` 实心徽标上的高对比文字色 |
| 风险警示 | `WARNING_BG` | `#fef7ec` | `#2a2216` | 警告横幅浅底 |
| 风险警示 | `WARNING_BORDER` | `#e9c992` | `#5c4626` | 警告横幅边框 |
| 风险警示 | `WARNING_BADGE_BG` | `#f5e2bf` | `#3d301c` | 警告徽章底色 |
| 风险警示 | `WARNING_BADGE_INK` | `#865715` | `#f1c580` | 警告徽章文字与状态点/进度条警告色 |
| 风险警示 | `WARNING_INK` | `#6e4811` | `#e8cfa3` | 警告横幅正文色 |
| 正负/信息徽标 | `POSITIVE_BADGE_BG` / `POSITIVE_BADGE_INK` | `#dcfce7` / `#166534` | `#1f4031` / `#86efac` | 已完成 / 正常 / 正向状态徽标与状态点 |
| 正负/信息徽标 | `NEGATIVE_BADGE_BG` / `NEGATIVE_BADGE_INK` | `#fee2e2` / `#b91c1c` | `#4a2626` / `#fca5a5` | 失败 / 异常 / 负向状态徽标与状态点 |
| 正负/信息徽标 | `INFO_BADGE_BG` / `INFO_BADGE_INK` | `#eaf2ff` / `#1d4e89` | `#1b3342` / `#94c6f5` | 信息高亮徽标 |
| 正负/信息徽标 | `HIGHLIGHT_BADGE_BG` / `HIGHLIGHT_BADGE_INK` | `#fff4d6` / `#8b6413` | `#4b3d1a` / `#e8c46a` | 暖色高亮徽标（非危险重点提示） |
| 星级稀有度 | `RARITY_FIVE_BG` / `RARITY_FIVE_INK` | `#fef3c7` / `#b45309` | `#4a3b16` / `#fbbf24` | 5 星徽章底与文字（实心指示器 `RARITY_FIVE_SOLID`：`#b45309` / `#fbbf24`） |
| 星级稀有度 | `RARITY_FOUR_BG` / `RARITY_FOUR_INK` | `#f3e8ff` / `#7c3aed` | `#362548` / `#c4b5fd` | 4 星徽章底与文字（实心指示器 `RARITY_FOUR_SOLID`：`#7c3aed` / `#c4b5fd`） |
| 星级稀有度 | `RARITY_THREE_INK` / `RARITY_THREE_SOLID` | `#2563eb` / `#2563eb` | `#60a5fa` / `#60a5fa` | 3 星文本与实心指示器 |
| 星级稀有度 | `RARITY_OTHER_BG` / `RARITY_OTHER_INK` | `#e8eef5` / `#485b73` | `#283545` / `#a9bdd6` | 低星级或无星级中性徽章 |
| 抽数分段填充 | `METER_GOOD_FILL` / `METER_MID_FILL` / `METER_HIGH_FILL` | `#cfe8d9` / `#ccd8e8` / `#f0d3d3` | `#1f4a37` / `#29405c` / `#552e34` | 仅限祈愿抽数分段柱/进度指示（配显式数字标签） |
| 合辑色板 | `CATEGORY_PALETTE[0..7]` | `#377d6a` `#466a9e` `#705a9b` `#855a2d` `#823b45` `#4b6b36` `#734b23` `#3d5e7d` | `#6bc4aa` `#7fb0d8` `#b19cd6` `#d4a46c` `#d88a92` `#97bd74` `#c99a66` `#8aa9c4` | 按合辑索引取色，前景固定配 `SOLID_BADGE_INK` |

- **`Tone` 四值语义映射**：

| `Tone` 变体 | 背景令牌 | 边框令牌 | 前景令牌 |
|---|---|---|---|
| `Tone::Neutral` | `CONTROL` | `BORDER` | `MUTED_INK` |
| `Tone::Accent` | `NAV_ACTIVE_BG` | `BORDER` | `NAV_ACTIVE_INK` |
| `Tone::Warning` | `WARNING_BG` | `WARNING_BORDER` | `WARNING_INK` |
| `Tone::Danger` | `DANGER_BG` | `DANGER_BORDER` | `DANGER_INK` |

### 非文本对比度、色觉包容与高对比度主题

1. **双主题 WCAG 对比度基线**：
   - 所有文本与徽标前景/背景组合满足 **WCAG 2.1 AA ≥ `4.5:1`**（包括正文、`NAV_ACTIVE_INK`/`NAV_ACTIVE_BG`、交互按钮三态、全部 `Tone` 与 `BadgeTone`、`CATEGORY_PALETTE` 搭配 `SOLID_BADGE_INK`）；
   - 所有非文本功能控件边界与图形满足 **WCAG 1.4.11 ≥ `3.0:1`**（`FOCUS_RING` 焦点环、`SWITCH_ON_TRACK`/`SWITCH_OFF_TRACK` 开关轨道与滑块、`progress_bar` 填充与 `PROGRESS_TRACK`、`status_dot` 状态点）；
   - 上述两类比例均由 [crates/ui/src/tests.rs](crates/ui/src/tests.rs)（`dual_theme_text_and_badge_tokens_meet_wcag_aa_contrast` 与 `dual_theme_non_text_ui_controls_meet_wcag_contrast`）在浅色/深色双主题下自动计算校验。
2. **发丝边 `BORDER` 的界定**：`BORDER`（`1px` 分隔线/卡片描边）属于低存在感结构辅助线，不独立承载 ≥ 3:1 交互控件辨识任务；可交互控件（按钮、输入框、开关）必须叠加底色明度差、悬停态及高对比 `FOCUS_RING` 确保可见边界。
3. **不仅靠颜色传达状态**：`status_dot`、星级稀有度（`RARITY_*`）、抽数分段（`METER_*_FILL`）与警示横幅必须同步搭配中文文本、星级数字或语义图标，兼顾红绿/蓝黄色觉障碍用户。
4. **Windows 高对比度与强制颜色原则**：严禁把纯背景色作为唯一区分状态或选中态的手段；所有交互组件必须声明完整 `AccessibilityRole` / `AccessibilityState` 与显式 `border_1()` 结构边线，避免在系统高对比模式下丢失边界或状态。

---

## 03 字体、行高、DPI 缩放与 7 档桌面字号阶梯

工作台字号全仓严格收口为以下 **7 档白名单**，业务页（`crates/workbench`）禁止裸写 `.text_size(px(...))` 与裸 `text(...)`，必须调用 [crates/ui/src/typography.rs](crates/ui/src/typography.rs) 排版原语：

| 档位 | 字号 | 代码常量 | 推荐字重 | 推荐原语函数 | 典型用途 |
|---|---|---|---|---|---|
| `page-title` | `30px` | `PAGE_TITLE` | `Regular (400)` | `page_title` / `responsive_page_title` | 页面顶部唯一主标题（`panel_with_actions`） |
| `detail-title` | `20px` | `DETAIL_TITLE` | `Bold / SemiBold` | `detail_title` | 详情主卡名称、子分类主标题 |
| `card-heading` | `16px` | `CARD_HEADING` | `SemiBold (600)` | `card_heading` | 卡片与区块标题、确认弹窗标题（`confirm_dialog`） |
| `control-body` | `14px` | `CONTROL` | `Regular / SemiBold` | `control_text` / `item_title` | 主/次/危险按钮、顶栏品牌词标、侧栏导航项、页签文字；列表条目主标题固定用 `item_title`（`SemiBold` + `INK`），**禁止**套进自定义实心按钮或用作长说明 |
| `compact-body` | `13px` | `BODY` | `Regular (400)` | `body_text` / `muted_text` / `tabular_value` | 卡片描述、列表副标题/描述、键值行（`property_line*`）、表单标签与次级说明 |
| `label-meta` | `12px` | `META` | `Regular / SemiBold` | `meta_text` | 状态条标签（`status_strip`）、徽章（`pill_badge`）、Tooltip、表格表头与元信息 |
| `eyebrow` | `11px` | `EYEBROW` | `SemiBold (600)` | `eyebrow_text` | **仅限**非阅读性的紧凑眉标、角标与微标签；严禁用于多句小字提示段落，常规阅读文本须 ≥ `12px` |

**排版刚性规则**：

1. **中文禁止负字距**：中文标题与标签不得使用负 `letter-spacing`。
2. **等宽数字对齐**：UID、版本号、祈愿抽数、时间、时长、文件大小与数量统计必须链式调用 `.tabular_nums()`（或直接用 `tabular_value` / `property_line_tabular`），避免数字变化导致列宽抖动。
3. **文本颜色不染色**：除错误（`DANGER_INK`）、成功/强调（`ACCENT`）与限定业务语义外，正文只在 `INK` / `BODY_INK` / `MUTED_INK` 三档内选色。
4. **列表条目三层视觉层级**：列表行、成就条目与结构化记录严禁标题/描述/元信息同字号同字重扁平堆砌，须明确区分：① `item_title`（`14px` `SemiBold` `INK`）+ 语义徽标 → ② `muted_text`（`13px` `MUTED_INK`）→ ③ `meta_text`（`12px` `MUTED_INK` `.tabular_nums()`）。
5. **去复读与克制提示**：左侧导航已具名的页面不写复读标题的页头副标题；无动作或一切就绪的空闲态直接返回 `None`，禁止渲染「暂无操作结果」「默认目录已载入」等占位提示框。

### 字体族、行高与 Windows DPI 缩放

- **字体族策略**：桌面端默认由 NSH 渲染引擎回退到 Windows 系统无衬线字体栈（英文/数字 `Segoe UI`、中文 `Microsoft YaHei UI`）；工作台界面**不**为普通数值整段切换等宽字体，数值对齐统一依赖 `.tabular_nums()`（仅命令行片断/诊断路径允许等宽呈现）。
- **行高规则**：保留 NSH 默认行高以保证中文汉字上下留白充足，禁止通过负外边距或写死过小高度压扁行高导致字形裁切。
- **Windows DPI 与系统文本缩放**：在 Windows `100% / 125% / 150%` 系统缩放下，含文字的按钮、卡片、状态条与标签不得写死容易截断中文的窄宽度或固定多行高度，必须采用自适应内容尺寸、`px`/`py` 内边距与 `.min_w(px(0.0))` / `.flex_wrap()` 保证文字不重叠、不溢出。

---

## 04 圆角、图标系统、控件尺寸、间距网格与窗口外壳

### 圆角标尺（仅 3 档 + 同心内圆角）

| 类别 | 值 | 代码常量 | 适用范围 |
|---|---|---|---|
| 细件指示条 | `2px` | `RADIUS_INDICATOR` | 页签底部分割指示条、极小进度微件（**不用于**侧栏或列表的选中竖条，见下文「选中态表达」） |
| 同心内圆角 | `4px` | `RADIUS_INNER` | 嵌套在 `RADIUS_CONTROL (6px)` 外框内且缩进 `MICRO (2px)` 的子按钮（如 `segment_button`） |
| 标准容器 | `6px` | `RADIUS_CONTROL` | 卡片、主/次/危险/图标按钮、输入框、弹窗面板、警示条（**严禁 > 6px**） |
| 胶囊 | `rounded_full()` | — | **仅限**开关控件（`toggle_switch*`）、轻量状态徽章（`pill_badge` / `reactive_tone_badge` / `quiet_badge` / `tone_badge`）、线性进度条轨道（`progress_bar`）与状态点（`status_dot`）/ 圆点头像（由共享原语统一封装，业务页禁止调用） |

### 选中态表达

- 侧栏导航项、列表行、可选卡片的选中态**只通过选项自身表面**表达：`NAV_ACTIVE_BG` 选中底 + `NAV_ACTIVE_INK` 文字/图标（可加粗）。
- **禁止**用前缘竖条、左侧色块或单侧边框（`border-l` 一类）标示选中：它破坏选项的圆角轮廓，并在已按文字对齐的列上多出一条竞争边线。
- 选中态必须同时声明 `AccessibilityState.selected`（导航项另加 `current: Page`），不能只靠颜色传达。
- 侧栏底部账号卡与导航项同一口径：选中只用 `NAV_ACTIVE_BG` + `NAV_ACTIVE_INK`（可加字重），禁止叠加 `ACCENT` 描边；副标题显示完整游戏 UID，悬浮 `styled_tooltip` 给出完整 UID。

### 图标系统

- **图标库与 SVG 规范**：工作台图标统一采用 Lucide 风格内联 SVG（集中定义于 [crates/ui/src/icons.rs](crates/ui/src/icons.rs)），规范为 `viewBox="0 0 24 24"`、`fill="none"`、`stroke="currentColor"`、`stroke-linecap="round"`、`stroke-linejoin="round"`，全量统一 `stroke-width="2"`。
- **尺寸档位**：统一消费 `genshin_go_ui::components::IconSize` 并通过 `icon_svg(markup, size)` 渲染：
  - `IconSize::Small` (`16px`)：行内装饰或紧凑条目图标；
  - `IconSize::Medium` (`20px`)：顶栏、侧栏导航与纯图标按钮标准图标；
  - `IconSize::Large` (`24px`)：独立空态/详情显著图标。
- **取色与纯图标按钮**：图标默认跟随 `INK` / `MUTED_INK`，选中态跟随 `NAV_ACTIVE_INK`；纯图标按钮统一调用 `icon_button`（固定 `36×36px`，内置 `IconSize::Medium` 图标，必配动态 `.label(...)` 与 `.tooltip(...)`）。
- **禁止字符伪图标**：严禁使用 Unicode 字符（如 `✓ ▾ ⋯ × →`）或 emoji 替代功能按钮图标或状态符号。

### 4px 间距网格与控件尺寸刻度

以 [crates/ui/src/spacing.rs](crates/ui/src/spacing.rs) 为唯一常量源：
- 间距常量：`HAIRLINE = 1.0`（发丝边/分隔线）、`MICRO = 2.0`（分段控件等微内距）、`SPACE_1 = 4.0`、`SPACE_2 = 8.0`、`SPACE_3 = 12.0`、`SPACE_4 = 16.0`、`SPACE_5 = 20.0`、`SPACE_6 = 24.0`、`SPACE_7 = 28.0`。
- 所有 `.p()`、`.px()`、`.py()`、`.gap()` 必须使用 `4` 的倍数（`0 / 1 / 2px` 仅限边线与微内距）。
- 常用标准节奏：页面内边距宽窗 `28px`（`SPACE_7`）/ 窄窗 `12px`（`SPACE_3`），区块间距 `12–16px`（`gap_3` / `gap_4`），卡片内边距 `16px`（`SPACE_4`），弹窗内边距 `24px`（`SPACE_6`）。

| 控件原语 | 高度 / 尺寸 | 内边距 / 内部刻度 | 字号 / 图标 |
|---|---|---|---|
| 主 / 次 / 危险按钮（`primary_button` / `button` / `danger_button`） | 约 `36px`（内容自适应） | `px(SPACE_4)` `16px` / `py(SPACE_2)` `8px` | `14px`（`CONTROL`） |
| 纯图标按钮（`icon_button`） | `36 × 36px` | 居中 | `IconSize::Medium`（`20px`） |
| `TEXT_INPUT`（`search_input` / `uid_input` / `path_input` / `compact_input` / `styled_input`） | `Regular`: `h(36px)`；`Compact`: `h(26px)` | 按 `InputWidth` 封顶（`Compact` `120` / `Uid` `220` / `Search` `320` / `Standard` `360` / `Path` `520px`），禁止随宽窗铺满整行 | `14px`（`CONTROL`） |
| 侧栏导航项（`sidebar` `page_button`） | `h(40px)` | 展开 `px(12px)` / 收起 `px(4px)` | `14px` + `20px` 图标 |
| 分段控件项（`segmented_control` + `segment_button`） | 约 `32px` | 外轨 `p(2px)` + `gap(2px)`；项 `px(12px)` `py(4px)` | `13px`（`BODY`） |
| 开关控件（`toggle_switch_sized`） | `Regular`: `48 × 24px`；`Compact`: `36 × 20px` | 滑块拇指 `16px`，内距 `4px` / `2px` | — |
| 状态点（`status_dot`） | `Small`: `6px`；`Medium`: `8px`；`Large`: `12px` | — | — |
| 进度条（`progress_bar`） | `Thin`: `4px`；`Regular`: `8px` | 满宽圆角胶囊 | — |
| 表格 / 数据列表行（规划规范） | 建议紧凑 `36–40px` | `px(SPACE_3)` `12px` / `py(SPACE_2)` `8px` | `12px` 表头 / `13px` 行内容 |

- **同行对齐约束**：同一水平工具栏或表单操作行内的按钮与 `styled_input` 保持 `36px` 视觉高度对齐与垂直居中（`items_center()`）。

### 窗口外壳、响应式断点与防溢出

以 [crates/ui/src/spacing.rs](crates/ui/src/spacing.rs) 为断点常量源、[crates/workbench/src/launcher.rs](crates/workbench/src/launcher.rs) 的 `WorkbenchAppearance` 为调度器：

| 常量 / 部位 | 阈值 / 尺寸 | 行为与归属 |
|---|---|---|
| 默认桌面启动尺寸 | `1920 × 1080` | [apps/desktop/src/lib.rs](apps/desktop/src/lib.rs) `WINDOW_SIZE` / `AppOptions.size`、[nsh.json](nsh.json) `window.defaultSize` 与 [crates/core/src/settings.rs](crates/core/src/settings.rs) `WindowSettings::default()`（所有桌面平台，横屏比例）；可在设置「启动与窗口」调整并持久化到 `window.width/height`，保存后下次启动生效，屏幕工作区较小时由 NSH 自动适配 |
| 窗口最小尺寸 | `760 × 600` | [nsh.json](nsh.json) `window.minSize`（`nsh run`/打包）、`apps/desktop/src/lib.rs` `MainWindowOptions`（`cargo run`）与设置项钳制下限（`MIN_WINDOW_WIDTH/HEIGHT`）；同时是全工作台无水平越界与信息可操作下限基线 |
| 顶栏（`launcher-topbar`） | 高度 `48px` | 承载侧栏切换、品牌标与深浅模式按钮；窗口隐藏系统标题栏（`TitleBarStyle::Hidden`）后，应用顶栏按 `title_bar()` 报告的系统控制区宽度留出左右安全留白，整条可拖拽，最小化/最大化/关闭由平台绘制并响应 |
| `SIDEBAR_EXPANDED_WIDTH` / `SIDEBAR_COLLAPSED_WIDTH` | `212px` / `72px` | 侧栏展开与仅图标收起态宽度；状态持久化至本地配置 `appearance.sidebar_collapsed`，由用户点击顶栏按钮或设置项手动切换（不做视口自动折起） |
| `CONTENT_NARROW_MAX_WIDTH` / `CONTENT_MAX_WIDTH` / `CONTENT_WIDE_MAX_WIDTH` | `880px` / `1120px` / `1280px` | 三档内容区居中最大宽度上限（`launcher-page-shell`），滚动条贴窗右缘，避免 `1920×1080` 最大化后整行失控拉伸；窄单栏表单页用 `880`、标准页用 `1120`、高密度筛选/图鉴/记录页用 `1280` |
| `HERO_MAX_HEIGHT` | `320px` | 首页启动 Hero 卡片高度上限，防止超宽/全屏下纵向膨胀 |
| `NARROW_CONTENT_WIDTH` | `560px` | 内容区宽度低于 `560px` 触发窄窗布局（页边距降为 `12px`，多栏切换为单栏或堆叠） |
| `OVERVIEW_ONE_COLUMN_WIDTH` / `OVERVIEW_TWO_COLUMN_WIDTH` | `480px` / `960px` | 总览卡片网格列数按内容区宽度在 `1 / 2 / 4` 列间切换（其中祈愿分析在 `< NARROW_CONTENT_WIDTH` 即 `< 560px` 时提前切换为 1 列，避免保底卡片内容在 `760×600` 窄窗拥挤或裁切） |
| `TIGHT_CONTENT_WIDTH` | `280px` | 极窄内容区保护阈值 |

**防溢出强制写法**：所有弹性子容器（`flex_1` / `flex_row` 内文本或包裹容器）必须显式补 `.min_w(px(0.0))` 或 `.flex_wrap()`，确保在 `760×600` 窄窗、`1040×720` 测试宽窗与默认 `1920×1080` 视口下均零水平越界。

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
  ├── keyboard.rs    全局焦点管理器、FocusGroup、register_button* / register_input 与 with_modal_scope
  ├── dialog.rs      共享模态/内联导入弹窗壳层（焦点隔离与安全 Esc 取消）
  ├── pagination.rs  共享分页数学、页码状态与已注册焦点的翻页条
  ├── motion.rs      桌面动效时长、缓动与按压缩放令牌，统一守卫 reduce_motion()
  ├── components.rs  工作台共享按钮、卡片、状态条、分段控件、开关、confirm_dialog、徽章等
  └── tests.rs       双主题 WCAG AA 文本/徽标与 1.4.11 非文本对比度、宽窄视口、弹窗焦点陷阱与 roving focus 单测
        │
        ▼  业务页只组合语义原语与页面状态，缺失变体先扩 crates/ui
crates/workbench (页面装配、视图模型与业务状态；零裸颜色/零裸 .on_press/零 rounded_full/零裸 text()/input()/dialog())
```

### `crates/ui` API 约定

- **构造器与强类型 Props**：共享组件通过构造器与配置 struct（如 `confirm_dialog` + `ConfirmDialogProps`、`alert_banner(Tone, ...)`、`styled_input_with(StyledInputProps)`、`styled_tooltip(StyledTooltipProps, ...)`、`toggle_switch_sized`）暴露语义变体与状态，不向业务层透传裸 `AdaptiveColor` 或裸圆角数值。
- **扩展而非页内重塑**：遇到新变体或新徽章/进度样式时，先在 `crates/ui` 增加语义令牌与原语并补充 `crates/ui/src/tests.rs` 单测，再供 `crates/workbench` 调用，禁止在业务页临时拼装样式覆盖。
- **字号原语**：统一使用 [crates/ui/src/typography.rs](crates/ui/src/typography.rs) 导出的 `page_title`、`responsive_page_title`、`detail_title`、`card_heading`、`control_text`、`body_text`、`muted_text`、`meta_text`、`eyebrow_text`、`tabular_value`。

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
| 一级页面容器 | `panel` / `panel_with_actions`（位于 [crates/workbench/src/launcher/sidebar.rs](crates/workbench/src/launcher/sidebar.rs)，`pub(super)`） | 唯一页头（`page_title` + `muted_text` 副标题 + 可选右侧操作）与自适应 `Scroll` 内容区；后续下沉 `crates/ui` |
| 主操作按钮 | `primary_button` / `primary_button_with` / `reactive_primary_button_with` / `primary_focusable_button` | **同一视口/同一决策组最多 1 个**；必须走防错原语自动匹配 `PRIMARY_INK`（禁止业务页手写 `.bg(PRIMARY_BG)` 或嵌入 `control_text`） |
| 次操作按钮 | `button` / `action_button` / `action_button_with` / `reactive_action_button` / `focusable_button` | 辅助动作、取消、切换与跳转直接使用次按钮原语（禁止外包冗余 `secondary_button_style(...)`）；需返回焦点句柄时用 `focusable_button` |
| 危险确认按钮 | `danger_button` / `danger_button_with` / `danger_button_style` | 不可逆删除/移除确认的主危险操作（禁止业务页手写 `.bg(DANGER_SOLID_BG)`） |
| 纯图标与内联图标 | `icon_button` / `icon_svg`（配合 `IconSize`） | 纯图标按钮 `36×36px`，自动注册焦点并绑定 `label` 与 `styled_tooltip` |
| 高危确认弹窗 | `confirm_dialog` + `ConfirmDialogProps` | 自动挂载 `with_modal_scope`、`Enter`/`Esc` 默认取消、关闭后焦点归还 `restore_to` |
| 分段单选切换 | `segmented_control` + `segment_button`（`SegmentButton`） | 自带 `.self_start()` 内在宽度，互斥选项禁止并排放两个 `primary_button`；内置 `FocusGroup` 左右方向键巡航 |
| 常规/可点击卡片与空态 | `card_surface` / `card_button` / `empty_state` + `card_heading` | `card_surface` 默认 `.items_start()` 保住子按钮与分段控件固有宽度；全宽区显式 `.w_full()`；独立按钮放 `action_row()` 或 `form_stack()` |
| 渐进披露区块 | `disclosure_section` / `disclosure_section_with` + `DisclosureProps` | 历史明细表、近 7 日/月历记录、空闲替代安装面板、大量校验问题清单默认折叠（`default_open: false`），只在标题条给出摘要计数 |
| 警示横幅与语义输入框 | `alert_banner(Tone, ...)` / `alert_banner_with_id` / `search_input` / `uid_input` / `path_input` / `compact_input` / `styled_input*` | 警示/降级反馈使用带语义图标的 `alert_banner*`（禁止用 `.bg(CONTROL)` 手拼）；按字段语义选择限宽输入框，避免铺满整行；闲置无事时不渲染「暂无…」`Notice::info` |
| 悬浮提示与焦点工具 | `styled_tooltip(StyledTooltipProps, ...)`、`keyboard::{create_focus_group, register_button_in_group, with_scope, restore_focus, restore_focus_with, current_focus}`、`motion::*` | 禁止在业务页手写 `tooltip()` 样式或绕过 `keyboard`/`motion` |
| 页内状态条与键值行 | `status_strip` / `status_strip_with_id` / `property_line` / `property_line_tabular` | 展示当前 UID、来源、采集时间与数量；`property_line*` 为固定 `96px` 标签列 + 自适应值列；**同一信息不在页面正文重复堆叠第二条状态行** |
| 分页与翻页条 | `pagination::{PageWindow, PageState, PagerProps, pager, pager_status, pager_buttons}`（[crates/ui/src/pagination.rs](crates/ui/src/pagination.rs)） | 统一总页数计算、越界夹紧、筛选归零、页码状态与焦点注册按钮；`id_prefix` 保持既有 `test_id` 契约 |
| 归档导入弹窗 | `dialog::{modal_dialog, panel_dialog}` + `ModalDialogProps` / `PanelDialogProps`（[crates/ui/src/dialog.rs](crates/ui/src/dialog.rs)） | 自动封装模态焦点隔离、安全 `Esc` 取消与标题/正文/动作布局；业务页不再手写重复弹窗骨架 |
| 轻量状态徽章与进度原语 | `quiet_badge` / `tone_badge` / `reactive_tone_badge` / `pill_badge` / `pill_badge_with_text_id` / `status_dot` / `progress_bar` | 胶囊圆角与线性进度条统一封装于 `crates/ui`，业务页禁止直接调用 `.rounded_full()` |
| 分隔线与开关选中态 | `hairline` / `vertical_hairline` / `toggle_switch` / `toggle_switch_with` / `toggle_switch_sized` / `toggle_switch_sized_with` / `selectable_button` | `1px` 水平/垂直发丝分隔线、内置焦点注册、开关尺码与无障碍状态 |

### 高频复合模式规范与待收敛原语

1. **页签（Tabs）**：内容区顶层分页签采用横向排布（`Tablist` + `Tab` + `selected`），当前激活项以加粗文字 + `2px–3px` `ACCENT` 底部指示条（或互斥选项组改用 `segmented_control`）标识，并支持组内左右方向键切换；各业务页现存自建页签（如设置/图鉴/已拥有角色）后续统一抽入 `crates/ui` 共享原语。
2. **数据表格（Table）**：表头使用 `TABLE_HEADER` + `12px` 半粗文字，数值/时间/抽数列右对齐并链式 `.tabular_nums()`，行高保持 `36–40px`；排序与筛选状态必须显式可见且可一键重置；筛选/翻页后按领域主键保留当前选中项；超长表格（祈愿记录、背包、成就）优先在 `Scroll` 下虚拟化或分页，宽表窄窗下允许内部横向滚动。
3. **非阻塞通知（Toast）与 `alert_banner` 分工**：需要留存页面上下文的错误、权限受限、离线降级与前置引导使用内联 `alert_banner`；短暂操作回执后续如需 Toast 原语，须遵守右下角/底居中非阻塞出现、不遮挡主按钮、可手动关闭、且**绝不**用自动消失 Toast 替代失败错误态。
4. **加载态选型**：< `300ms` 瞬时更新直接静默完成不闪占位；可量化进度任务（下载、校验、同步进度）使用 `progress_bar` + 中文阶段/百分比；不可量化局部异步刷新使用内联状态文案并禁用重复触发按钮，禁止伪造零值或遮罩锁死整页。
5. **滚动归属**：一级页面垂直主滚动归属 `panel` 外层 `Scroll`（避免内外双垂直滚动条互相抢滚轮）；内部表格仅在窄窗下启用横向滚动（或限高大列表独立虚拟滚动）；同页筛选切换回顶部，一级页面切换默认保持页面已挂载状态。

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

1. **二次确认**：必须弹出独立确认浮层（优先复用 `genshin_go_ui::components::confirm_dialog`，涉及不可逆数据清理时要求展示确认对象如完整 UID 或明确范围）。
2. **模态焦点隔离**：必须包裹在 `genshin_go_ui::keyboard::with_modal_scope` 中，使 `Tab` / `Shift+Tab` 仅在弹窗内循环。
3. **安全键盘默认**：弹窗打开后默认焦点与 `Enter` 行为指向**安全项（「取消」）**，不可误触确认；`Esc` 必须安全关闭弹窗；关闭后通过保存并传入 `confirm_dialog` 的 `restore_to: Option<FocusHandle>` 归还焦点到触发按钮。
4. **语义着色**：不可逆确认按钮使用 `DANGER_SOLID_BG` / `DANGER_SOLID_INK`（或警告区使用 `DANGER_*`），不得伪装成常规主操作或终端绿。

### 3. 键盘与无障碍合同

- **禁止裸点击**：业务组件中所有可点击元素**必须**通过 `genshin_go_ui::keyboard::register_button` / `register_button_with_handle`（或调用已封装注册的 `genshin_go_ui::components` 按钮原语）挂载事件，禁止在业务代码中直接写 `.on_press(...)` 绕过键盘焦点系统。
- **组内方向键（Roving Focus）**：分段控件（已由 `create_focus_group` + `segmented_control` 落地并有单测）、横向页签栏与可选列表应支持 `Left` / `Right`（或 `Up` / `Down`）在同组内巡航焦点，`Tab` 跳出该控件组。
- **全局快捷键约定**：如为页面接入全局快捷键（如 `Ctrl+F` 搜索、`Ctrl+,` 设置、`F5` 刷新），必须遵循 `0ms` 动效频率闸门，并在对应触发控件的 `styled_tooltip` 文案内显式标注快捷键组合。
- **输入框稳定挂载**：遵循 [CODING_STANDARDS.md](CODING_STANDARDS.md) 规定，通过 `genshin_go_ui::keyboard::register_input`（或 `styled_input()`）注册并将 `input()` 挂载在稳定节点上（显隐切换用 `computed` + `Styled::hidden`，不放进订阅 `SignalEquals::Never` 的 `dynamic`）。
- **语义标签与读屏验收**：声明正确的 `AccessibilityRole`（`Button` / `Switch` / `Tab` / `Tablist` / `Navigation` / `Progressbar` / `Alert` / `AlertDialog`）与 `AccessibilityState`（`selected` / `checked` / `expanded` / `disabled` / `invalid`）；**所有纯图标按钮必须同时提供可读 `.label(...)` 与 `.tooltip(...)`**；新页面或重大交互改版须使用 Windows **讲述人（Narrator）**走通主流程。

### 4. 玩家文案与格式合同

- **术语一致**：严格遵守 [GLOSSARY.md](GLOSSARY.md) 规范名称（如区分「米哈游账号」与「游戏角色」、「社区签到」与「游戏签到」、「内置抓包」与「游戏内代理」、「背包快照文件」），严禁出现其 `_Avoid_` 排除词；导航项、页面标题与空态统一使用「已拥有角色」，涉及账号与角色时分行展示「米哈游账号」与「游戏角色 / 游戏 UID」，不混写。
- **技术词零泄露**：界面面向普通玩家，只陈述可感知的状态与动作；严禁出现 `GOOD`（含「GOOD 文件」「GOOD v3」等组合）、`GUID`、`goodKey`、`内部 ID`、`SQLite`、`DPAPI`、`按需懒加载`、`已缓存图片`、`离线占位`、`普通启动`、`补签`、`保底上限` 等开发/内部实现或已废除词汇。上述禁词以 [crates/workbench/src/launcher/tests.rs](crates/workbench/src/launcher/tests.rs) 的 `FORBIDDEN_PLAYER_JARGON`（12 项子串匹配）及 [App.test.tsx](App.test.tsx) 为自动校验源。
- **按钮动词化与确认弹窗结构**：
  - 按钮直接陈述动作对象（如「删除」「导入背包快照」「检查更新」），不写冗余「确认删除」；需要文件选择或二次输入时可配 `…`，弹窗内取消按钮统一写「取消」；
  - 确认弹窗标题以问句具名操作对象（如「确认删除 UID 123456789 的历史记录？」），正文只交代影响范围、不可逆后果与是否自动备份，不重复标题。
- **标点与措辞**：中文完整说明句使用全角标点（`。`、`，`、`：`、`？`），按钮、徽章、表头与短键值标签不加句号；不使用「操作成功」「请您」等客套话或空泛感叹号。
- **数字、时间与截断格式**：
  - 日期时间统一采用 `YYYY-MM-DD HH:mm`（带时区或基准时区时标注 `+08:00` / `UTC+8`），时长写成「X 小时 Y 分」；大数按语境千分位分隔或带中文单位；中文与英文/数字之间原则留半角空格（如 `UID 123456789`、`第 1/3 页`）；
  - 表格或卡片内允许截断的长路径/长名称必须加 `.min_w(px(0.0))` 防止撑破，关键截断文本按需通过 `styled_tooltip` 展示全文。

### 5. 图片/头像、数据可视化与系统通知

- **图片与头像**：角色/物品头像保持固定宽高比容器避免加载抖动；圆形头像或徽标仅在 `crates/ui` 内通过 `rounded_full()` 封装；图片未下载或离线加载失败时显示中性底色/通用 SVG 占位，严禁向玩家展示「离线占位」「按需懒加载」等内部说明。
- **数据可视化边界**：祈愿分布条按有利/中段/高水位固定消费 `METER_GOOD_FILL` / `METER_MID_FILL` / `METER_HIGH_FILL`；合辑/分组配色按索引顺序消费 `CATEGORY_PALETTE` 并配 `SOLID_BADGE_INK`，不得与星级稀有度色（`RARITY_*`）混用。
- **Windows 系统通知（[ADR 0008](docs/adr/0008-role-data-notifications.md)）**：仅在用户开启角色实时便笺提醒时触发，文案直陈角色与当前阈值/状态（如洞天宝钱/树脂/探索派遣提醒），同事件周期内去重防刷屏，禁止发送广告、引导评分或非必要重复提示。

---

## 07 动效频率闸门、时长准则与 Motion Inventory

Genshin-Go 作为高密度桌面工具（`Operate` 模式），动效的唯一职责是解释状态变化、确立触发源关系或衔接结构突变，严禁在高频路径增加感知延迟。完整决策树与审查标准见 [motion-gate.md](.agents/skills/nsh-design-guides/references/motion-gate.md)。

### 1. 动效频率闸门

| 触发类型 / 使用频率 | 桌面工作台典型场景 | 闸门判定与预算 |
|---|---|---|
| **键盘触发** | `Tab` / `Shift+Tab` 焦点移动、`Enter` / `Esc`、快捷键 | **0ms（严禁动效）** |
| **高频（100+ 次/天）** | 左侧主导航切换、设置页签切换、页面路由切换、列表筛选 | **0ms（即时切换）** |
| **功能性数据** | 祈愿记录表、成就完成数、游玩时长条刷新与滚入复用行 | **0ms（不播放入场/刷新重播）** |
| **中频（数十次/天）** | 按钮与列表行悬停浅底（≤ `120ms`）、按压微缩（`150ms`）、开关切换 | **≤ 150ms** 克制微反馈（只动色彩洗白或 `scale(0.97)`） |
| **偶发浮层与布局变化** | 高危 `confirm_dialog`、触发源 Popover/Tooltip、Toast、用户主动收起侧栏 | **150–250ms**（弹窗/抽屉/Toast 例外上限 `350ms`，绝不超过 `400ms`，退场快于进场） |
| **罕见 / 首次时刻** | 首次初始化引导、关键完成里程碑反馈 | 可克制点缀，仍遵守时长上限与 `reduce_motion()` |

### 2. 时长、缓动与物理硬约束

- **常规 UI `< 300ms`**：悬停着色 ≤ `120ms`（`MICRO_MS`），按压反馈 `100–160ms`（`PRESS_MS = 150ms`），Tooltip/小 Popover `125–200ms`（同组连续悬浮后续项跳过延迟与动画），下拉菜单 `150–220ms`，确认弹窗/抽屉常规 `200ms` 进 / `150ms` 出（例外上限 `350ms`，绝不超过 `400ms`），退场必须快于进场。
- **禁用 `ease-in`**：进场与退场统一使用 `ease-out`（推荐强曲线 `cubic-bezier(0.23, 1, 0.32, 1)` 或软着陆 `cubic-bezier(0.22, 1, 0.36, 1)`）；同屏位移用 `ease-in-out`（`cubic-bezier(0.77, 0, 0.175, 1)`）；悬停着色用 `ease`；持续进度条用 `linear`。
- **物理真实与 GPU 通道**：禁用 `scale(0)`——浮层统一从 `scale(0.95) + opacity: 0` 起步；Popover 锚定触发源角落，居中弹窗保持居中；只动画 `opacity`、`transform` 与颜色令牌（侧栏折起等明确用户操作除外，可单次调用 `LayoutAnimation`）；动效状态必须在组件体创建一次，全局响应 `reduce_motion()`（全部退化为 `0ms` 即时切换）。标准时长与守卫集中在 [crates/ui/src/motion.rs](crates/ui/src/motion.rs)。

### 3. 工作台基线 Motion Inventory

新增或改版包含动效/浮层的页面前，须先在本表（或对应 Spec）登记条目并通过频率闸门；完成时在真实窗口与 `reduce_motion()` 下逐行核验：

| 交互 / 状态变化 | 频率 | 闸门判定 | NSH 实现与参数（含退场） | `reduce_motion()` | 现状 |
|---|---|---|---|---|---|
| 左侧主导航、页签与筛选切换 | 100+/天 | `0ms`（高频即时） | 无动效，直接切换 `NAV_ACTIVE_BG` 与内容视图 | 即时切换 | 已满足（`0ms`） |
| 键盘焦点移动、`Esc`/`Enter` 触发 | 键盘路径 | `0ms`（严禁动效） | 无动效，`FOCUS_RING` 即时绘制或关闭 | 即时切换 | 已满足（`0ms`） |
| 数据表格、祈愿与成就统计刷新 | 功能数据 | `0ms` | 无波浪重播或闪烁入场，数值变更直出 | 即时切换 | 已满足（`0ms`） |
| 按钮 / 导航项 / 列表行悬停 | 数十次/天 | `<= 120ms` 微反馈 | 背景过渡到 `*_HOVER_BG`（`MICRO_MS = 120ms`），不放大卡片 | 即时切换 | 已实现（`button_surface` / `card_button` / `selectable_button` / `icon_button` 已接 `MICRO_MS`；侧栏与分段项保持 `0ms`） |
| 主/次/危险/图标按钮按压反馈 | 数十次/天 | `120–160ms` | 整按钮 `scale(0.97)`（图标按钮 `0.95`），`PRESS_MS = 150ms` `ease_out` | `scale(1.0)` 即时响应 | 已实现（`button_surface` / `card_button` / `icon_button` / `selectable_button` 已接并守卫 `reduce_motion()`） |
| 侧栏展开 ↔ 仅图标收起（`212 ↔ 72px`） | 偶发 | 仅用户手动触发时过渡 | 手动按钮触发单次 `LayoutAnimation`（`LAYOUT_MS = 200ms` `EaseInEaseOut`）；无视口自动折起 | `0ms` 即时跳变 | 已实现（`toggle_sidebar` 调用 `motion::animate_layout_once()`，守卫 `reduce_motion()`） |
| 高危确认弹窗（`confirm_dialog`） | 偶发 | `200ms` 进 / `150ms` 出 | 遮罩 `DIALOG_BACKDROP.opacity(0.45)` 淡入 + 弹窗居中 `scale(0.95) -> 1.0` + `opacity`，`DIALOG_ENTER_MS = 200ms` `ease_out` | `0ms` / `ModalAnimation::None` | 已实现进场与 `reduce_motion()` 守卫；退场走平台关闭路径 |
| Tooltip / Popover / 菜单浮层 | 偶发 | `150ms` 进 / `120ms` 出 | Tooltip 首次延迟 `TOOLTIP_FIRST_DELAY_MS = 150ms`；Popover/菜单从触发源锚点 `scale(0.95)` + `4–8pt` 位移展开 | `0ms` 显隐 | 部分实现（`styled_tooltip` 已接 150ms 延迟与 `reduce_motion()`；Popover/菜单浮层动画待按需实现） |
| 长任务 / 抓取 / 下载进度反馈 | 持续状态 | 明确进度语义 | `progress_bar` 宽度按真实进度更新（`linear`）或简洁状态文案内联更新，不使用全屏闪烁动效 | 静态文本与确定条直显 | 静态宽度直显，无过渡动画 |

---

## 08 AI 编写、评审核验分工与验证闭环（Rules for Agents）

| 规则 | 要求（✓ DO / × DON'T） | 把关层级 |
|---|---|---|
| 颜色单源 | 只使用 [crates/ui/src/tokens.rs](crates/ui/src/tokens.rs) 语义令牌；禁止在业务文件中新建 `AdaptiveColor::rgb(...)`、禁止调用 `theme()`、禁止用纯黑 `#000000` / `black()`（仅 `DIALOG_BACKDROP` 定义豁免） | `scripts/check-static.ps1` 自动门禁 |
| 间距与圆角 | 间距/内边距严格走 `4px` 网格（`0/1/2` 仅边线/微调）；容器圆角 ≤ `6px`（仅 `2/4/6` 常量与 `2/6` 字面量）；`rounded_full()` 仅限 `crates/ui` 共享原语 | `scripts/check-static.ps1` **部分自动**（自动拦截字面量 `.p/.px/.py/.gap(px(N))`、`.rounded(px(...))`、`.rounded_lg/xl/2xl` 与业务页 `.rounded_full()`；闭包/常量间距、`.m*`/`.w`/`.h`/`gap_N()` 靠代码评审） |
| 选中态 | 选中只用 `NAV_ACTIVE_BG` / `NAV_ACTIVE_INK` 表面表达；禁止前缘竖条/单侧边框；声明 `selected` 无障碍状态 | 代码评审 + 截图审校 |
| 字号与排版原语 | 只使用 `30 / 20 / 16 / 14 / 13 / 12 / 11px` 7 档字号；`crates/workbench` 禁止裸 `.text_size(px(...))` 与裸 `text(...)`；数字与统计列加 `.tabular_nums()`，中文不用负字距 | `scripts/check-static.ps1` 自动门禁（字面量字号、裸 `text(...)`、业务页 `.text_size(px(..))`）+ 代码评审（`.tabular_nums()` 与字距） |
| 键盘与模态安全 | 所有按钮经 `genshin_go_ui::keyboard::register_button*` 注册，输入框经 `register_input` / `styled_input*` 注册；高危弹窗复用 `confirm_dialog`（或包在 `with_modal_scope` 内），`Enter`/`Esc` 默认取消并归还焦点 | `scripts/check-static.ps1` 自动门禁（禁裸 `.on_press` / 裸 `input()` / `alert_dialog` / 无 `with_modal_scope` 的 `dialog()`）+ `genshin-go-ui` 单测 + [tests/.fixture/.windows](tests/.fixture/.windows) |
| 对比度与非文本可见性 | 双主题文本/徽标 WCAG AA ≥ `4.5:1`，焦点环/开关/进度/状态点 WCAG 1.4.11 ≥ `3.0:1` | `crates/ui/src/tests.rs` 自动单测 + 截图审校 |
| 视口、防拉伸与限宽 | 弹性节点加 `.min_w(px(0.0))`；一级内容走 3 档居中 `max_w`（`880/1120/1280`），覆盖 `760×600`、`1040×720` 与 `1920×1080` 最大化；按钮不横向撑满行，输入框按语义限宽；玩家文案无内部技术词 | `LayoutHarness::assert_page_ui_contract`（含渲染期对比度、防按钮拉伸、限宽输入与 `1920×1080` 断言）+ [App.test.tsx](App.test.tsx) |
| 防错原语与渐进披露 | 主/危险按钮禁止手写 `.bg(PRIMARY_BG/DANGER_SOLID_BG)`；次按钮禁止重复包 `secondary_button_style`；明细/日历/历史列表默认折叠（`disclosure_section*`）；空闲态不显示「暂无…」`Notice::info`；列表条目遵守 3 级字号层级 | `scripts/check-static.ps1` 自动门禁 + `LayoutHarness` 列表层级契约 + 代码评审 |
| 动效与频率闸门 | 编码前更新 Motion Inventory 并过频率闸门；禁键盘/高频动画、禁 `ease-in`、禁 `scale(0)`、常规 `< 300ms`、尊重 `reduce_motion()` | [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md) 评审与清单检查 + `motion_tokens_stay_within_the_desktop_budget` 单测 |
| UX 五态与视觉审校 | 单屏主按钮 ≤ 1；五态完整无假零值/无重复状态行；运行 `./scripts/capture-ui.ps1 -Seeded -Page <page>` 导出真实渲染图并与 `docs/genshin-go.fig` 并排审校 | 人工 / 评审检查 + `./scripts/capture-ui.ps1 -Seeded`（注入隔离夹具数据后输出 `1040×720`、`760×600` 与 `1920×1080` 双主题六视图截图） |

### 四步组件与页面核验闭环

每次涉及 `crates/ui` 或 `crates/workbench` 的界面改动，均须走完以下核验闭环（仅跑无头单测不能证明视觉排版正确；完整快检与合并前全量验收命令见 [AGENTS.md](AGENTS.md)）：

1. **静态门禁**：`./scripts/check-static.ps1`（零豁免拦截 `theme()`、裸 `AdaptiveColor::rgb`、字面量字号/间距/圆角越界、业务页裸 `text()`/`input()`/`dialog()`、手写 `.bg(PRIMARY_BG/DANGER_SOLID_BG)`、冗余 `secondary_button_style`、空闲「暂无…」`Notice::info`、裸 `.on_press` 与文档断链）。
2. **设计系统单测**：`cargo test --locked -p genshin-go-ui`（验证双主题 WCAG AA 文本/徽标与 1.4.11 非文本对比度、按钮与输入框防拉伸、折叠区默认收起、roving focus 与安全弹窗焦点陷阱及归还）。
3. **页面布局契约**：`cargo test --locked -p genshin-go-workbench --lib`（通过 `LayoutHarness::assert_page_ui_contract` 在空态与真实填充态下校验 `760×600` 窄窗、`1040×720` 宽窗、`1920×1080` 最大化视口、渲染期对比度、防按钮拉伸、限宽输入框、列表三层排版、展开/收起侧栏、双主题、玩家文案及 `test_id` 唯一性）。
4. **真机全视口有数据截图与清单收口**：`./scripts/capture-ui.ps1 -Seeded -Page <page>` 输出 `light-wide`、`dark-wide`、`dark-narrow`、`light-narrow`、`light-max`、`dark-max` 六张截图（覆盖 `1040×720`、`760×600` 与 `1920×1080` 最大化视口；涉及侧栏或错误态时另行截图核验），对照 [docs/genshin-go.fig](docs/genshin-go.fig) 逐组执行 [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md) 的 `Accessibility checklist`、`Finishing checklist`、`Design review checklist` 与 `motion-gate` 检查。

---

## 应用图标

- **使用版本**：`agy-final-1`，老板于 2026-12-10 选定（agy 生成）。设计为紫蓝渐变圆角底 + 金色星环 + 白发蓝眼吉祥物，不重绘、不裁剪星环。
- **权威源**：`docs/design/icons/app-icon-source.png` 是唯一权威设计源图（1024×1024 原图归档）；`docs/design/icons/app-icon-master.png`（683×683）是处理后母版；`docs/design/icons/app-icon.ico` 与 `app-icon-16.png`、`app-icon-24.png`、`app-icon-32.png`、`app-icon-48.png`、`app-icon-64.png`、`app-icon-128.png`、`app-icon-256.png` 是导出物，禁止手工编辑，改设计替换源图后重新导出。文件构成、处理方式与导出命令见 [docs/design/icons/README.md](docs/design/icons/README.md)。
- **导出规则**：紧裁紫色圆角底至方框（不裁星环）；圆角外必须透明，不得带深色展示底或白底（避免黑角/白角）；边缘去混色并外延透明区前景色，缩放后不得有深色描边；ico 至少含 16 / 24 / 32 / 48 / 64 / 128 / 256。全部由 `docs/design/icons/export-icons.ps1` 从源图自动生成。
- **接入位置**：打包 exe 图标走 `nsh.json` 的 `"icon"`（指向 `app-icon-master.png`）；`cargo run` 开发构建的窗口/任务栏图标走 `apps/desktop/src/main.rs` 的 `AppOptions.icon`（指向 `app-icon.ico`）。
- **换图标同步清单**：替换 `app-icon-source.png` → 运行 `export-icons.ps1` → 确认 `nsh.json` 的 `"icon"` 仍指向母版（路径变化时同步修改；`main.rs` 按工作区布局查找 ico，仅当 ico 路径变化时同步）→ 重新打包并确认产物 exe 带图标（PowerShell `[System.Drawing.Icon]::ExtractAssociatedIcon`）→ 更新本节与 `docs/design/icons/README.md` 的版本与日期。
