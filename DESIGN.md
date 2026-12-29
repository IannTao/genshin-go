# Genshin-Go 桌面工作台 UI/UX 规范（DESIGN.md）

本文件是 Genshin-Go 桌面工作台唯一权威的跨页 UI/UX 规范，直接对齐 TSX 设计系统 [ui/design/tokens.ts](ui/design/tokens.ts) 与静态门禁（[scripts/check-static.ps1](scripts/check-static.ps1)）。

## 权威来源与冲突仲裁

发生冲突时按以下优先级裁决：

1. **跨页设计令牌、页面结构、桌面排版网格与 UX 交互契约**：以本文档 `DESIGN.md` 与 TSX 设计系统 [ui/design/](ui/design/tokens.ts) 为准。
2. **业务术语与玩家可见用语**：以 [GLOSSARY.md](GLOSSARY.md) 为准（严格使用规范名称，禁止其 `_Avoid_` 排除词）。
3. **NSH 组件实现、动效频率闸门与完成验收清单**：唯一 UI 规范与验收清单技能 [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md)（及其 [motion-gate.md](.agents/skills/nsh-design-guides/references/motion-gate.md)）配合纯 Rust 框架技能 [nsh](.agents/skills/nsh/SKILL.md) 执行，并与 [scripts/check-static.ps1](scripts/check-static.ps1) 零豁免门禁保持一致。设计方向探索、按需并排对比、真实截图视觉审计与只读评审交接按 [ui-design-workflow](.agents/skills/ui-design-workflow/SKILL.md) 执行；该 skill 不新增规范或数值，与之冲突时仍以本权威顺序与 `nsh-design-guides` 为准。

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

### 核心中性色与表面色板

| 令牌名 | 浅色 Hex | 深色 Hex | 角色与用途 |
|---|---|---|---|
| `PAPER` | `#efe9de` | `#101720` | 主工作区默认画布底色（浅色干爽沙米纸面，介于 `SURFACE` 与 `CARD` 之间） |
| `SURFACE` | `#e5ded0` | `#151f29` | 顶栏与左侧导航栏底色（浅色暖沙灰，比 `PAPER` 深一档；深色比页底亮一档） |
| `CARD` | `#fbf8f3` | `#17232d` | 卡片、输入框、次按钮与浮层面板底色（浅色微暖象牙） |
| `DIALOG_SURFACE` | `#fbf8f3` | `#1b2733` | 确认弹窗卡片面板底色（`ConfirmDialog` 使用） |
| `CONTROL` | `#ddd5c5` | `#1b2733` | 轻控件底、分段控件轨道、中性徽章底 |
| `TABLE_HEADER` | `#ece5d8` | `#1b2733` | 表头与结构化列表头底色 |
| `NAV_HOVER_BG` | `#dcd3c3` | `#1a2530` | 导航项与纯图标按钮悬停态底色 |
| `BORDER` | `#c6bca9` | `#304452` | 全仓唯一 `1px` 发丝边框与分隔线色 |
| `DIALOG_BACKDROP` | `#252a36` | `#000000` | **仅限**全屏模态遮罩使用；运行期配合 `DIALOG_BACKDROP.opacity(0.45)`（对应 `#252a3673` / `#00000073`），禁止用于文本或常规容器 |

### 文字与提示层级

| 令牌名 | 浅色 Hex | 深色 Hex | 角色与用途 |
|---|---|---|---|
| `INK` | `#252a36` | `#e6f0f5` | 页面主标题、卡片标题、重点字段值、常规标签文字 |
| `BODY_INK` | `#404756` | `#b9c8d2` | 大段正文、卡片描述与次级可读内容 |
| `MUTED_INK` | `#505766` | `#a6b8c6` | 页头副标题、标签名、时间戳、次要说明 |
| `DISABLED_INK` | `#888c96` | `#6f8494` | 禁用态控件文字色（与降透明度配合使用） |
| `TOOLTIP_BG` | `#252a36` | `#ebebeb` | 悬停提示框反转底色 |
| `TOOLTIP_INK` | `#fbf8f3` | `#171717` | 悬停提示框文字色 |

### 交互、强调与危险语义色

| 令牌名 | 浅色 Hex | 深色 Hex | 角色与用途 |
|---|---|---|---|
| `PRIMARY_BG` | `#252a36` | `#e8eef0` | 主操作按钮实心填充（浅色冷灰蓝深墨，深色亮石板白） |
| `PRIMARY_INK` | `#fbf8f3` | `#101720` | 主操作按钮文字色 |
| `ACCENT` | `#845e22` | `#83dfc3` | 强调色（浅色低饱和琥珀金 / 深色终端绿）：页签底部分割指示条、开关开启轨、进度条、确认成功态（不用于侧栏/列表的选中竖条） |
| `NAV_ACTIVE_BG` | `#ece2cd` | `#1b332e` | 导航选中态与选中态浅底 |
| `NAV_ACTIVE_INK` | `#674715` | `#83dfc3` | 导航选中态与选中按钮文字/图标色 |
| `DANGER_BG` | `#faeceb` | `#3d2225` | 危险提示条/错误卡片浅底 |
| `DANGER_BORDER` | `#d8a2a0` | `#70454a` | 危险区域边框 |
| `DANGER_INK` | `#b83c36` | `#f29b95` | 危险提示文本与轻量危险操作文字 |
| `DANGER_SOLID_BG` | `#b83c36` | `#a3453f` | 二次确认弹窗中的不可逆删除主按钮底色 |
| `DANGER_SOLID_INK` | `#fff0ee` | `#fff0ee` | 实心危险按钮文字色 |

- **键盘焦点环**：[ui/design/tokens.ts](ui/design/tokens.ts) 定义的 `focusRing`（浅色 `#845e22` / 深色 `#83dfc3`）由 `ui/design/components.tsx` 导出的单一 `focusRing()` 实现统一绘制 `2px` 环与 `1px` 偏移；输入框统一经共享 `TextInput` 原语提供 1px `BORDER` + 该焦点环，业务页不得复制 `focusRing` 实现或另起焦点环颜色。

### 交互状态与禁用态令牌

| 令牌名 | 浅色 Hex | 深色 Hex | 适用场景 |
|---|---|---|---|
| `BUTTON_HOVER_BG` | `#f4efe5` | `#1d2a36` | 次按钮悬停底色 |
| `BUTTON_PRESS_BG` | `#eae2d4` | `#22313e` | 次按钮、可点击卡片、纯图标按钮与可选项按压底色 |
| `PRIMARY_HOVER_BG` | `#363d4d` | `#f4f8fa` | 主操作按钮悬停底色 |
| `PRIMARY_PRESS_BG` | `#454d61` | `#dfe8eb` | 主操作按钮按压底色 |
| `DANGER_HOVER_BG` | `#a8322d` | `#8f3a35` | 实心危险按钮悬停底色 |
| `DANGER_PRESS_BG` | `#922b27` | `#7a2f2b` | 实心危险按钮按压底色 |
| `CONTROL_HOVER_BG` | `#d3cab8` | `#22313e` | 分段控件选项与可筛选芯片悬停底色 |
| `CARD_HOVER_BG` | `#f6f2ea` | `#1c2a35` | 可点击卡片悬停底色 |

- **禁用态规则**：
  - 按钮与输入框：禁用态统一以透明度 `0.5` 表现并同步退出焦点环与点击响应；
  - 开关控件（`toggle_switch*`）：使用 `.disabled_style` 设置 `opacity(0.55)` + `DISABLED_INK`，并保留无障碍 `disabled: true`；
  - 禁止只改文字颜色而不禁用点击/焦点，或把不可交互原因留白（必要时在按钮旁或下方给出简短原因说明）。
- **表格行与列表行交互态**：悬停统一用 `navHoverBg`（卡片列表用 `cardHoverBg`）；选中态仅用 `navActiveBg` + `navActiveInk` 表面底色并声明 `selected` 无障碍状态（禁止前缘竖条）；聚焦由共享组件 `focusRing` 统一绘制。

### 控件组件与限定业务语义色完整表

以下领域与控件色已**全量收拢**到 [ui/design/tokens.ts](ui/design/tokens.ts)，不得在业务模块另行声明字面色值或挪作一般装饰色：

| 分类 | 令牌名 | 浅色 Hex | 深色 Hex | 用途与约束 |
|---|---|---|---|---|
| 开关与轨道 | `SWITCH_OFF_TRACK` | `#847e72` | `#5c7182` | 开关关闭态轨道（满足 WCAG 1.4.11 ≥ 3:1） |
| 开关与轨道 | `SWITCH_ON_TRACK` | `#845e22` | `#83dfc3` | 开关开启态轨道（浅色琥珀金 / 深色终端绿） |
| 开关与轨道 | `SWITCH_OFF_THUMB` | `#fbf8f3` | `#e6f0f5` | 开关关闭态滑块拇指 |
| 开关与轨道 | `SWITCH_ON_THUMB` | `#fbf8f3` | `#142821` | 开关开启态滑块拇指 |
| 开关与轨道 | `PROGRESS_TRACK` | `#d5ccb9` | `#2a3a48` | `progress_bar` 未填充底轨 |
| 微件与对话单元 | `SUBTLE_BADGE_BG` | `#e6dfd1` | `#243440` | `BadgeTone::Subtle` 低存在感徽章底；`Button variant="secondary"` 柔填底（与 `CARD` ≥ `1.20:1`） |
| 微件与对话单元 | `SUBTLE_CELL_BG` | `#f4efe5` | `#1f2b35` | 弹窗内选项细格底色 |
| 微件与对话单元 | `SUBTLE_CELL_BORDER` | `#ccc2af` | `#344652` | 弹窗内选项细格边框；`secondary` 柔填按钮常态 `1px` 结构边线 |
| 微件与对话单元 | `SECONDARY_HOVER_BG` | `#ddd5c5` | `#2c3e4c` | `Button variant="secondary"` 悬停柔填底，配合悬停边框提亮至 `BORDER` |
| 微件与对话单元 | `SEGMENTED_THUMB_BG` / `SEGMENTED_THUMB_BORDER` | `#fbf8f3` / `#ccc2af` | `#243440` / `#3b5263` | `SegmentedControl` 抬升卡面滑块底与 1px 细边，零投影 |
| 微件与对话单元 | `DANGER_ICON_BG` | `#b83c361c` | `#f29b9524` | `ConfirmDialog destructive` 危险圆标 ~10% 语义浅底 |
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
| 星级图标槽位 | `RARITY_ICON_ONE_BG` / `BORDER` / `INK` | `#e8ebee` / `#b9c1c8` / `#3f4a55` | `#2a3541` / `#4a5b6a` / `#c7d3dd` | 1 星中性灰图标底、发丝边与前景 |
| 星级图标槽位 | `RARITY_ICON_TWO_BG` / `BORDER` / `INK` | `#dcebd8` / `#a6c4a0` / `#1f5a30` | `#223d2c` / `#446a50` / `#a8dbb0` | 2 星鼠尾草绿图标底、发丝边与前景 |
| 星级图标槽位 | `RARITY_ICON_THREE_BG` / `BORDER` / `INK` | `#d6e4f5` / `#9fbcdd` / `#194b85` | `#1e3a56` / `#3c607f` / `#a3caf5` | 3 星岩蓝图标底、发丝边与前景 |
| 星级图标槽位 | `RARITY_ICON_FOUR_BG` / `BORDER` / `INK` | `#e9dcf7` / `#c0a4dc` / `#5a2a9e` | `#382a52` / `#614d80` / `#d6c5ff` | 4 星薰衣草紫图标底、发丝边与前景 |
| 星级图标槽位 | `RARITY_ICON_FIVE_BG` / `BORDER` / `INK` | `#fbe6b4` / `#dfb864` / `#7a4308` | `#4a3a15` / `#7c6328` / `#fbd06b` | 5 星暖金/琥珀图标底、发丝边与前景 |
| 能力图标徽章 | `ABILITY_ICON_BG` / `BORDER` / `INK` | `#1f242d` / `#404756` / `#ffffff` | `#4a3a15` / `#7c6328` / `#ffffff` | 固有/主动天赋与命之座等透明底白色线稿能力图标圆底（`IconRef.kind` 为 `skill`/`passive`/`constellation`）：白线稿对浅/深底对比度约 `15.6:1` / `11.0:1`，未解锁 `0.65` 透明度合成后仍 ≥ `4.5:1`；不得用于武器/圣遗物/角色头像等其它图标 |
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
   - 所有非文本功能控件边界与图形满足 **WCAG 1.4.11 ≥ `3.0:1`**（`FOCUS_RING` 焦点环、`SWITCH_ON_TRACK`/`SWITCH_OFF_TRACK` 开关轨道与滑块、`progress_bar` 填充与 `PROGRESS_TRACK`、`status_dot` 状态点）；白色线稿能力图标（`ABILITY_ICON_BG` 圆底 + `ABILITY_ICON_INK`）双主题对比度均 ≥ `4.5:1`；
   - 上述两类比例由 `ui/design/tokens.ts` 的 `LIGHT`/`DARK` 调色板与双主题真实截图审校共同保证。
2. **发丝边 `BORDER` 的界定**：`BORDER`（`1px` 分隔线/卡片描边）属于低存在感结构辅助线，不独立承载 ≥ 3:1 交互控件辨识任务；可交互控件（按钮、输入框、开关）必须叠加底色明度差、悬停态及高对比 `FOCUS_RING` 确保可见边界。
   - **浅色三层平面门槛**：纯平无投影下由 `SURFACE`（暖沙侧栏/顶栏）/ `PAPER`（沙米画布）/ `CARD`（微暖象牙卡片）拉开三层明度：`CARD/PAPER ≥ 1.08:1`、`PAPER/SURFACE ≥ 1.06:1`、`CARD/SURFACE ≥ 1.15:1`，发丝边 `BORDER/CARD ≥ 1.40:1`、`CONTROL/CARD ≥ 1.20:1`；当前色板实测约 `1.14:1` / `1.11:1` / `1.26:1` / `1.78:1` / `1.38:1`，深色色板保持不变。`PillBadge` 胶囊使用统一 `24px` 高度与等宽数字：正向状态采用中性 `CARD` 底 + `1px` `BORDER` 实线边 + 仅绿色勾选图标 + `INK` 墨字；待核验状态采用透明底 + `1px` 虚线 `BORDER` + 虚环图标；警告/危险保留语义浅底与图标；全部色值必须随 `colorScheme()` 响应式更新。`StatusChip` 以 done/pending/warning/danger 语义封装该状态徽标。
3. **不仅靠颜色传达状态**：`status_dot`、星级稀有度（`RARITY_*`）、抽数分段（`METER_*_FILL`）与警示横幅必须同步搭配中文文本、星级数字或语义图标，兼顾红绿/蓝黄色觉障碍用户。
4. **Windows 高对比度与强制颜色原则**：严禁把纯背景色作为唯一区分状态或选中态的手段；所有交互组件必须声明完整 `AccessibilityRole` / `AccessibilityState` 与显式 `border_1()` 结构边线，避免在系统高对比模式下丢失边界或状态。

---

## 03 字体、行高、DPI 缩放与 7 档桌面字号阶梯

工作台字号全仓严格收口为以下 **7 档白名单**，TSX 页面禁止白名单外字号字面量，统一从 [ui/design/typography.ts](ui/design/typography.ts) 导入常量：

| 档位 | 字号 | 代码常量 | 推荐字重 | 推荐原语函数 | 典型用途 |
|---|---|---|---|---|---|
| `page-title` | `30px` | `PAGE_TITLE` | `Regular (400)` | `page_title` / `responsive_page_title` | 页面顶部唯一主标题（`panel_with_actions`） |
| `detail-title` | `20px` | `DETAIL_TITLE` | `Bold / SemiBold` | `detail_title` | 详情主卡名称、子分类主标题 |
| `card-heading` | `16px` | `CARD_HEADING` | `SemiBold (600)` | `CardHeading` | 卡片与区块标题、确认弹窗标题（`ConfirmDialog`） |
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
6. **字重分层（仅 `600 / 500 / 400` 三档）**：禁止回潮 `700` 或更重字重。`600`（SemiBold）用于页面/卡片/详情/列表条目标题、强调型主数值与关键状态；`500`（Medium）用于按钮、页签、筛选芯片、导航选中项、分节小标题与字段标签；`400`（Regular）用于正文、描述、元信息、未选中选项与 `30px` 页标题。
7. **可见字段标签与 `LABEL_SPINE`**：搜索框、路径输入、窗口尺寸与插件数值等表单控件必须有可见字段标签（`FormRow`、筛选工具栏内的 `InlineField` 或高密度非工具栏行的 `CompactField`），不得只依赖 `placeholder` 或 `accessibilityLabel`；标签列统一使用 [ui/design/spacing.ts](ui/design/spacing.ts) 的 `LABEL_SPINE = 96px`（配合 `SPACE_3 = 12px` 列间距），窄窗可换行但不隐藏标签。筛选工具栏内一律使用 `InlineField`：可见 `12px`/`500` 标签与控件同一行、垂直居中、间距 `6px`（`INLINE_FIELD_GAP`），与控件 `accessibilityLabel` 一致；`CompactField` 仅保留给非工具栏的高密度内联行，仍是“可见 `12px` 标签位于输入上方”的登记例外。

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
| 胶囊 | `999px` | — | **仅限**共享原语 `ui/design/components/`（经 `ui/design/components.tsx` barrel 导出）内的开关、徽章、进度条与状态点/头像；业务页面禁止自造胶囊形状 |

### 选中态表达

- 侧栏导航项、列表行、可选卡片的选中态**只通过选项自身表面**表达：`NAV_ACTIVE_BG` 选中底 + `NAV_ACTIVE_INK` 文字/图标（可加粗）。
- **禁止**用前缘竖条、左侧色块或单侧边框（`border-l` 一类）标示选中：它破坏选项的圆角轮廓，并在已按文字对齐的列上多出一条竞争边线。
- 选中态必须同时声明 `AccessibilityState.selected`（导航项另加 `current: Page`），不能只靠颜色传达。
- 侧栏底部账号卡与导航项同一口径：选中只用 `NAV_ACTIVE_BG` + `NAV_ACTIVE_INK`（可加字重），禁止叠加 `ACCENT` 描边；副标题显示完整游戏 UID，悬浮 `styled_tooltip` 给出完整 UID。

### 图标系统

- **图标库与 SVG 规范**：工作台图标统一采用 Lucide 风格内联 SVG（集中定义于 [ui/design/icons.ts](ui/design/icons.ts)），规范为 `viewBox="0 0 24 24"`、`fill="none"`、`stroke="currentColor"`、`stroke-linecap="round"`、`stroke-linejoin="round"`，全量统一 `stroke-width="2"`。
- **尺寸档位**：统一消费 [ui/design/components.tsx](ui/design/components.tsx) 的 `ICON_SMALL`（16）/ `ICON_MEDIUM`（20）/ `ICON_LARGE`（24）并通过 `Icon` 渲染：
  - `IconSize::Small` (`16px`)：行内装饰或紧凑条目图标；
  - `IconSize::Medium` (`20px`)：顶栏、侧栏导航与纯图标按钮标准图标；
  - `IconSize::Large` (`24px`)：独立空态/详情显著图标。
- **取色与纯图标按钮**：图标默认跟随 `INK` / `MUTED_INK`，选中态跟随 `NAV_ACTIVE_INK`；纯图标按钮统一调用 `icon_button`（固定 `36×36px`，内置 `IconSize::Medium` 图标，必配动态 `.label(...)` 与 `.tooltip(...)`）。
- **禁用字符伪图标**：严禁使用 Unicode 字符（如 `✓ ▾ ⋯ × →`）或 emoji 替代功能按钮图标或状态符号。

### 三级容器语义与去卡套卡

纯平终端界面靠三层稳定表面建立层级，**禁止卡片套卡片**（`Card` 内不得再嵌 `Card` 或带边框的浮层卡片）：
1. **画布层（`PAPER`）**：一级 `Scroll` 页面背景，只承载 `launcher-page-shell` 内边距与居上限宽。
2. **卡片层（`Card`）**：`CARD` 底色 + `1px BORDER` 发丝边 + `6px` 圆角 + `SPACE_4` 卡片内边距，承载一个语义区块；卡片标题用 `CardHeading`，操作放 `ActionRow` / `PageToolbar`。
3. **卡内分组层**：卡片内部不再起第二张卡片，改用 `SURFACE` / `CONTROL` / `SUBTLE_CELL_BG` 平面底色分组，组间用共享 `Hairline`（`1px BORDER`）分隔；可点击行用 `SelectableButton` / `FilterChip` 的选中表面，不再叠加第二层描边卡片。

### 4px 间距网格与控件尺寸刻度

以 [ui/design/spacing.ts](ui/design/spacing.ts) 为唯一常量源：
- 间距常量：`HAIRLINE = 1.0`（发丝边/分隔线）、`MICRO = 2.0`（分段控件等微内距）、`SPACE_1 = 4.0`、`SPACE_2 = 8.0`、`SPACE_3 = 12.0`、`SPACE_4 = 16.0`、`SPACE_5 = 20.0`、`SPACE_6 = 24.0`、`SPACE_7 = 28.0`、`LABEL_SPINE = 96.0`（`FormRow` / `SettingsRow` / `PropertyRow` 等表单与键值列的统一可见标签列宽）。
- 所有 `.p()`、`.px()`、`.py()`、`.gap()` 必须使用 `4` 的倍数（`0 / 1 / 2px` 仅限边线与微内距）。
- 常用标准节奏：页面内边距宽窗 `28px`（`SPACE_7`）/ 窄窗 `12px`（`SPACE_3`），区块间距 `12–16px`（`gap_3` / `gap_4`），卡片内边距 `16px`（`SPACE_4`），弹窗内边距 `24px`（`SPACE_6`）。

| 控件原语 | 高度 / 尺寸 | 内边距 / 内部刻度 | 字号 / 图标 |
|---|---|---|---|
| 主 / 次 / 危险按钮（`primary_button` / `button` / `danger_button`） | 约 `36px`（内容自适应） | `px(SPACE_4)` `16px` / `py(SPACE_2)` `8px` | `14px`（`CONTROL`） |
| 纯图标按钮（`icon_button`） | `36 × 36px` | 居中 | `IconSize::Medium`（`20px`） |
| 文本输入框（`Input` + `TextInput` 外壳） | 标准 `36px`；紧凑 `28px` | 搜索输入建议 `<= 320px`、UID 输入 `<= 220px`、路径输入 `<= 520px`，禁止随宽窗铺满整行；支持前置图标、清空按钮与 `invalid` 错误描边态 | `14px`（`CONTROL`） |
| 侧栏导航项（`sidebar` `page_button`） | `h(40px)` | 展开 `px(12px)` / 收起 `px(4px)` | `14px` + `20px` 图标 |
| 分段控件项（`segmented_control` + `segment_button`） | 约 `32px` | 外轨 `p(2px)` + `gap(2px)`；项 `px(12px)` `py(4px)` | `13px`（`BODY`） |
| 开关控件（`toggle_switch_sized`） | `Regular`: `40 × 22px`；`Compact`: `34 × 18px` | 滑块拇指 `16px` / `14px`，1px 微边，内距 `2px` / `1px` | — |
| 状态点（`status_dot`） | `Small`: `6px`；`Medium`: `8px`；`Large`: `12px` | — | — |
| 进度条（`progress_bar`） | `Thin`: `4px`；`Regular`: `8px`；分段格 `6px` | 满宽圆角胶囊；填充 `scaleX` `200ms ease-out`，顶部标签 + 右侧 `tabular-nums` 读数 | — |
| 表格 / 数据列表（`DataTable`） | 表头 `36px`（`TABLE_HEADER`）；紧凑行 `38px` | `px(SPACE_3)` `12px`；数值列右对齐 `tabular-nums`；行选中仅 `navActiveBg` / `navActiveInk`，严禁左竖条 | `12px` 表头 / `13px` 行内容 |

- **同行对齐约束**：同一水平工具栏或表单操作行内的按钮与输入框保持 `36px` 视觉高度对齐与垂直居中（`alignItems: "center"`）。

### 窗口外壳、响应式断点与防溢出

以 [ui/design/spacing.ts](ui/design/spacing.ts) 为断点常量源、[ui/shell/AppShell.tsx](ui/shell/AppShell.tsx) 及页面窗口宽度信号为调度器：

| 常量 / 部位 | 阈值 / 尺寸 | 行为与归属 |
|---|---|---|
| 默认桌面启动尺寸 | `1920 × 1280` | [apps/desktop/src/lib.rs](apps/desktop/src/lib.rs) `WINDOW_SIZE` / `AppOptions.size`、[nsh.json](nsh.json) `window.defaultSize` 与 [crates/core/src/settings.rs](crates/core/src/settings.rs) `WindowSettings::default()`（所有桌面平台，横屏比例）；可在设置「启动与窗口」调整并持久化到 `window.width/height`，保存后下次启动生效。屏幕工作区小于该尺寸时由 NSH 按可见边框与任务栏工作区等比约束并居中，不把标题栏或底部挤出可见工作区 |
| 窗口最小尺寸 | `760 × 600` | [nsh.json](nsh.json) `window.minSize`（`nsh run`/打包）、`apps/desktop/src/lib.rs` `MainWindowOptions`（`cargo run`）与设置项钳制下限（`MIN_WINDOW_WIDTH/HEIGHT`）；同时是全工作台无水平越界与信息可操作下限基线 |
| 顶栏（`launcher-topbar`） | 高度 `48px` | 承载侧栏切换、品牌标与深浅模式按钮；窗口隐藏系统标题栏（`TitleBarStyle::Hidden`）后，应用顶栏按 `title_bar()` 报告的系统控制区宽度留出左右安全留白，整条可拖拽，最小化/最大化/关闭由平台绘制并响应 |
| `SIDEBAR_EXPANDED_WIDTH` / `SIDEBAR_COLLAPSED_WIDTH` | `212px` / `72px` | 侧栏展开与仅图标收起态宽度；状态持久化至本地配置 `appearance.sidebar_collapsed`，由用户点击顶栏按钮或设置项手动切换（不做视口自动折起） |
| `CONTENT_NARROW_MAX_WIDTH` / `CONTENT_MAX_WIDTH` / `CONTENT_WIDE_MAX_WIDTH` | `1120px` / `1440px` / `1600px` | 三档内容区居中最大宽度上限（`launcher-page-shell`），滚动条贴窗右缘；默认 `1920×1280` 宽屏扣掉 `212px` 展开侧栏后主内容区约 `1707px`，三档分别居中限宽而不把页面挤在中间：窄单栏表单页用 `1120`（避免阅读行长失控）、标准页与系统设置双列分组面板用 `1440`、高密度数据页用 `1600`（几乎铺满宽屏内容区） |
| `HERO_MAX_HEIGHT` | `320px` | 首页启动 Hero 卡片在宽窗并排布局时的最大高度，防止超宽/全屏下纵向膨胀；内容区窄于 `NARROW_CONTENT_WIDTH` 时改为文案在上、立绘在下的纵向布局并允许高度自适应，避免窄窗立绘被压窄裁切 |
| `NARROW_CONTENT_WIDTH` | `560px` | 内容区宽度低于 `560px` 触发窄窗布局（页边距降为 `12px`，多栏切换为单栏或堆叠） |
| `OVERVIEW_ONE_COLUMN_WIDTH` / `OVERVIEW_TWO_COLUMN_WIDTH` / `OVERVIEW_SIX_COLUMN_WIDTH` | `480px` / `960px` / `1280px` | 总览与数据卡片网格列数按内容区宽度切换：祈愿/图鉴在 `1 / 2 / 4` 列间切换（祈愿在 `< NARROW_CONTENT_WIDTH` 即 `< 560px` 时提前 1 列，避免保底卡片在 `760×600` 窄窗拥挤或裁切）；背包在 `1 / 2 / 3` 列间切换；账户页 6 项统计/数据指标在窄窗 2 列、标准 3 列，内容区 `>= 1280px`（默认 `1920×1280`）时切换为单行 6 列，避免 6 项指标配 3 列出现孤行或纵向拉长 |
| `TIGHT_CONTENT_WIDTH` | `280px` | 极窄内容区保护阈值 |

**防溢出强制写法**：所有弹性子容器（`flex_1` / `flex_row` 内文本或包裹容器）必须显式补 `.min_w(px(0.0))` 或 `.flex_wrap()`，确保在 `760×600` 最小窗口、`1040×720` 中间测试视口与默认 `1920×1280` 宽屏视口下均零水平越界。

---

## 05 页面骨架、`ui/design/` 组件边界与 NSH 0.10.1 适配

### 分层契约（TSX 表现层与纯 Rust 原生服务分离）

```text
nsh-core / nsh-base (桥接运行时、原生窗口、键盘焦点、Dialog 生命周期、无障碍原语)
ui/ (全部 TSX/TS 界面源码)
  ├── App.tsx / shell/AppShell.tsx  隐藏标题栏、导航栏、设置页与页面编排；BridgeHost Ready 握手后才挂载
  ├── design/tokens.ts              唯一双主题语义调色板 p() 与 Tone 映射
  ├── design/spacing.ts             4px 网格步进、<= 6px 圆角、侧栏/顶栏与响应式断点常量
  ├── design/typography.ts          7 档桌面字号白名单（11/12/13/14/16/20/30px）
  ├── design/icons.ts               Lucide 风格 SVG 图标集（stroke-width="2"）
  ├── design/components.tsx         共享原语 barrel（保持 ./components 导入契约）
  ├── design/components/            按组件拆分的单文件原语：Icon / Button / IconButton / Card / Avatar /
  │                                 CardHeading / BodyText / StatusDot / StatusStrip / PillBadge / RarityBadge /
  │                                 RarityIcon / AlertBanner / NoticeBanner / ToastStack / Popover / ProgressBar / DisclosureSection / SegmentedControl /
  │                                 ToggleSwitch / SwitchRow / Pagination / FormRow / PropertyRow / CompactField / InlineField / TextInput /
  │                                 ModalDialog / EmptyState /
  │                                 ConfirmDialog / ContentDialog / FilterChip / SelectableButton / QuietLink /
  │                                 PageHeader / PageToolbar / ToolbarCard / FilterBar / ToolbarGroup / PageTabs / SelectControl / Hairline / StepIndicator /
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
- **常量单源**：字号只从 [ui/design/typography.ts](ui/design/typography.ts) 导入 `PAGE_TITLE`（30）、`DETAIL_TITLE`（20）、`CARD_HEADING`（16）、`CONTROL`（14）、`BODY`（13）、`META`（12）、`EYEBROW`（11）；间距/圆角/断点只从 [ui/design/spacing.ts](ui/design/spacing.ts) 导入；颜色只从 [ui/design/tokens.ts](ui/design/tokens.ts) 的 `p()` 读取。

### NSH 0.10.1 已知框架边界与适配规则

| 框架行为 | 本仓强制适配规则 |
|---|---|
| NSH 默认正文与缺省颜色不匹配沙米浅色/冷石板深色双主题 | 所有文本显式使用 `typography.ts` 字号常量与 `p()` 语义色；所有边线显式传 `p().border` |
| TSX 弹性行内长文本/长路径可能挤出窄窗 | `flex: 1, minWidth: 0` 或 `flexWrap: "wrap"`；一级页面内容限制在 `CONTENT_*_MAX_WIDTH` 内居中 |
| 业务 TSX 直接挂载原生 `AlertDialog` / `Dialog` 会绕过共享焦点与默认取消合同 | 高危确认复用 `ConfirmDialog`，内容表单复用 `ContentDialog` / `ModalDialog`；`scripts/check-static.ps1` 零豁免拦截 |
| 组件函数只运行一次，信号值需在 JSX/响应式属性或回调中读取 | 页面状态放在信号中，通过表达式或 `<If when={...}>` / `<Each of={...}>` 渲染动态内容 |
| 原生运行时安装前页面若提前订阅会得到默认快照 | 根 TSX 通过 `BridgeHost` / `FixtureHost` / `ProfileHost` 的 `Ready` 事件握手；订阅用 token 释放并防止陈旧 Promise 快照覆盖回调 |
| TSX 运行时无法直接承载业务/数据/平台服务 | 页面只消费 `genshin-go/native` 强类型读取模型与动作；Rust 侧保留领域服务、分页、归档与平台访问 |

### 权威复用原语目录

所有 10 个工作台页面共享同一 TSX 外壳与 `ui/design/components.tsx` 原语，禁止另起炉灶拼接顶栏/页头或重复造轮子：

| 语义角色 | 权威原语（`ui/design/components.tsx` 与 `ui/design/icons.ts`） | 使用约束 |
|---|---|---|
| 页面容器与页头 | `PageHeader` / `ToolbarCard` / `FilterBar` / `ToolbarGroup` / `PageTabs` + `Scroll` + `launcher-page-shell` + `CONTENT_*_MAX_WIDTH` | 统一 30px 页面标题 + 右侧操作行（`PageHeader`）、设计稿 `toolbar-card` 卡片筛选工具栏（`ToolbarCard` 内边距 `10px 14px`、`gap 10px`，或背包 `FilterBar` 内边距 `10px 12px`、`gap 8px`；统一 `CARD` 底 + `1px BORDER` + `6px` 圆角）、左右 `ToolbarGroup`（`space-between`，`align="end"` 用 `margin-left:auto` 贴右、窄屏整体换行）与锁定精细下划线指示条（无轨道框、`0ms` 即时切换）的 `PageTabs`；`PageToolbar` 仅作为未迁移页面的历史兼容行，新页面与已迁移页面禁止裸用；窄窗内容保留 4px 网格内边距 |
| 主操作按钮 | `Button variant="primary"`（`ui/design/components.tsx`） | **同一视口/同一决策组最多 1 个**；使用 `primary` 变体自动匹配主色前景（禁止页面手写主色背景）；可带 `icon` 前置或 `trailingIcon` 后置图标（展开/折叠箭头） |
| 次操作按钮 | `Button variant="secondary"`（柔填）/ `outline`（描边）/ `ghost` + `size="xs"` | 辅助动作、取消、切换与跳转直接使用；`secondary` 为 `SUBTLE_BADGE_BG` 柔填底 + `SUBTLE_CELL_BORDER` `1px` 结构边线，悬停过渡到 `SECONDARY_HOVER_BG` + `BORDER`（双主题常态底色与 `CARD` ≥ `1.20:1`），与 `outline`（`CARD` 原底 + `1px BORDER`）及 `ghost`（透明无边）三档明确区分；**筛选工具栏内的「重置/清空筛选」统一用 `Button variant="ghost" size="xs"`**（高 `28px`、左右内边距 `10px`、`12px`/`500` 文字，`BUTTON_XS_HEIGHT` / `BUTTON_XS_PADDING_X`）；设计稿 `.gg-btn.is-sm` 的常规紧凑动作映射 `Button size="sm"`（高 `28px`、左右内边距 `10px`、`13px`/`500` 文字，`BUTTON_SM_HEIGHT` / `BUTTON_SM_PADDING_X`），`xs` 保持工具栏 `28px`/`12px` 档不回归；带边界的同级动作优先 `outline`，图标按钮用 `IconButton` 并带 `label` + `tooltip`；`loading` 锁定测量宽度并提供 `busy` 语义 |
| 危险确认按钮 | `ConfirmDialog destructive` / `Button variant="danger"` | 不可逆删除/移除确认的主危险操作（禁止页面手写危险底色） |
| 纯图标与内联图标 | `IconButton` / `Icon` + `ICON_*`（`ui/design/icons.ts`） | 图标 `16/20/24px`；SVG 必须 `stroke-width="2"`，禁止 Unicode 伪图标 |
| 高危确认弹窗 | `ConfirmDialog` | 默认焦点在取消、Tab 在取消/确认间循环、Enter/Esc 默认取消、关闭归还触发按钮焦点 |
| 内容弹窗 | `ContentDialog` / `ModalDialog` | 焦点陷阱、Esc 安全关闭与可滚动内容；业务页不再手写重复弹窗骨架 |
| 分段单选切换 | `SegmentedControl` / `SelectControl` / `TextInput` | 自带选项组与 roving arrow 焦点，互斥选项禁止并排放两个主按钮；`SelectControl` 下拉菜单项为无框菜单行，仅用 `navActiveBg` / `navActiveInk` 与悬停底色区分选中，支持分组标题与右侧 `14px` 选中勾，展开时箭头 `180°` 旋转（守卫 `reduceMotion()`）；`dense` 变体统一为 `28px` 行内设置触发器（共享 subtle cell 表面），**筛选工具栏内选择器与搜索框统一 `size="sm"`**（高 `32px`、`12px` 文字，`TOOLBAR_CONTROL_HEIGHT` / `TOOLBAR_CONTROL_PADDING_X`），宽度消费 `TOOLBAR_VERSION_WIDTH`（版本 `128px`）、`TOOLBAR_SORT_WIDTH`（排序 `148px`）、`TOOLBAR_SEARCH_WIDTH`（搜索 `210px`）、`FILTER_BAR_SEARCH_WIDTH_220`（背包 `.filter-bar` 搜索 `220px`）等 token，窄窗允许收缩不溢出 |
| 筛选芯片与可选项 | `FilterChip` / `SelectableButton` / `QuietLink` | 筛选芯片对齐设计 `.chip`：高 `28px`、左右内边距 `10px`、圆角 `6px`、`12px`/`500` 文字、`gap 5px`、`1px BORDER`，支持可选 `icon`（`14px`，与文字同色），未选中 `BODY_INK` + `CARD`，选中 `navActiveBg` + `navActiveInk`（悬停保持选中底），禁止页面再手写 chip 样式或 `.chip` 替代物；祈愿 W-06 `.gg-pill-btn` 透明 pill 复用 `FilterChip variant="pill"`（高 `28px`、左右内边距 `10px`、圆角 `6px`、`1px` 透明边、透明底、`13px`/`400` `MUTED_INK`、`gap 4px`；选中 `navActiveBg` + `navActiveInk` + `1px BORDER` + `500`；非选中悬停 `navHoverBg` + `INK`；支持 `disabled`；token `TOOLBAR_PILL_HEIGHT` / `TOOLBAR_PILL_PADDING_X` / `TOOLBAR_PILL_GAP`），禁止页面再手写 pill；候选项用 `SelectableButton`（36px、选中表面 + `selected` 状态）；内联低强调跳转用 `QuietLink`，顶部同级带边界操作优先使用 `Button variant="outline"`；步骤流程用 `StepIndicator`，复选用 `Checkbox` |
| 表单行与字段标签 | `FormRow` / `InlineField` / `CompactField` + `LABEL_SPINE` | 表单/搜索/路径/数值字段必须有可见标签并使用统一 96px 标签列（窄窗可换行但不隐藏）；**筛选工具栏内使用 `InlineField`**（`12px`/`500` 可见标签与控件同一行、垂直居中、`gap 6px` = `INLINE_FIELD_GAP`）；`CompactField` 仅保留给非工具栏的高密度内联行（可见标签在输入上方）；禁止在 `PageToolbar`/`ToolbarCard`/`FilterBar` 内使用堆叠 `CompactField`；禁止仅靠 `placeholder` 或 `accessibilityLabel`；不新增说明性 hint 槽位 |
| 常规/可点击卡片与空态 | `Card` / `SubtleCell` / `EmptyState` / `CardHeading` | 禁止卡片套卡片；`Card` 默认承载 `CARD` + `BORDER` 卡片表面与 `SPACE_4` 内边距，`nested` 承载无边框 `SUBTLE_CELL_BG` 卡内分组，`onPress` 复用共享可点击卡片的悬停/按压/焦点环；卡内无框平面分组与指标格统一用 `SubtleCell`（无边框、无投影、可选 `label`/`value` 指标对与平面点击态）；业务页不得自绘 `borderWidth + borderRadius + card` 卡片壳；`Card` 默认保持子按钮与分段控件固有宽度；独立按钮放 `ActionRow`；空态给出唯一主引导 CTA |
| 渐进披露区块 | `DisclosureSection` | 历史明细表、近 7 日/月历记录、空闲替代安装面板、大量校验问题清单默认折叠；标题条为 `CARD` 面 + 悬停描边提亮，左箭头 `90°` 旋转（守卫 `reduceMotion()`），内容经 `Collapsible(reveal, SPRING_DISCLOSURE)` 平滑推动下方内容，`summary` 以右对齐等宽计数徽标呈现 |
| 警示横幅与语义输入框 | `AlertBanner` / `NoticeBanner` / `TextInput` | 警示/降级反馈使用带语义图标的 `AlertBanner`，首行 `32px` 对齐并支持尾部紧凑操作钮（`actionLabel` / `onAction`），正向提示（`accent`）保持 `CARD` 中性底 + `1px BORDER` + 仅绿色图标；桥接 `{ tone, message }` 通知统一经 `NoticeBanner` 映射，业务页不再复制 tone 适配器；输入框经共享 `TextInput` 统一 1px 边框 + 2px `FOCUS_RING` + 1px 偏移，支持前置图标、清空按钮与 `invalid` 错误描边态，按字段语义限宽（搜索/UID/路径），避免铺满整行；空闲无事不渲染「暂无…」占位 |
| 表格与数据列表 | `DataTable` | 统一 `6px` 圆角 `1px BORDER` 表框、`36px` `TABLE_HEADER` 可排序表头、`38px` 紧凑行、数值右对齐 `tabular-nums`；行选中仅用 `navActiveBg` / `navActiveInk` 表面（严禁前缘竖条）；排序由 `sort` / `onSortChange` 受控；超长虚拟长表保留现有 `List` 底层实现 |
| 浮层、提示与轻提示栈 | `Popover` / `ToastStack` | `Popover` 基于 NSH `Overlay` 锚定，`scale(0.96) + opacity` 与触发源 `6px` 位移默认 `160ms` 进 / `120ms` 出（可按表面传 `enterMs`/`exitMs`，守卫 `reduceMotion()`），纯平 `1px BORDER` 零投影，`Esc` 与点击外部关闭并归还焦点；`ToastStack` 固定右下角非阻塞、最多 3 条、逐条可手动关闭，`180ms` 进 / `140ms` 非对称快退，支持尾部紧凑操作钮（如「展开查看」），`danger` 不自动消失 |
| 悬浮提示与焦点工具 | `Tooltip`、`ViewRef`、`controlRef` | 禁止手写悬浮样式或绕过组件焦点管理；键盘默认取消与归还由 `ConfirmDialog` / `ModalDialog` 统一处理；非控件表面的信息 tooltip 必须配可键盘聚焦的 `IconButton` 提示入口（如数据来源说明） |
| 页内状态条与键值行 | `StatusStrip` / `PropertyRow` | 展示当前 UID、来源、采集时间与数量；`PropertyRow` 统一 `regular`（13px 标签 + 14px 值）与 `compact`（12px 标签 + 13px 值）变体及 96px `LABEL_SPINE`（仅窄卡片网格可用 `layout="stacked"`），数值默认等宽对齐；**同一信息不在页面正文重复堆叠第二条状态行** |
| 分页与翻页条 | `Pagination` / `pageWindow` | 统一总页数计算、越界夹紧、筛选归零与页码按钮；翻页条统一置于列表底部（列表顶部最多保留只读计数/状态文本）；页码按钮用 `pageWindow` 显示首页、尾页与当前页邻页，`<=7` 页全列、长页以省略号折叠，当前页以 `navActiveBg` / `navActiveInk` 表面和 `aria-current="page"` 标识；760 窄窗自动换行且按钮不压缩，保持既有 `testId` 契约与新增 `{testID}-page-{n}` 页码 `testId` |
| 轻量状态徽章与进度原语 | `PillBadge` / `StatusChip` / `RarityBadge` / `RarityIcon` / `StatusDot` / `ProgressBar` | 胶囊圆角与线性/分段进度条统一封装于共享原语，业务页禁止自造胶囊形状；`PillBadge` / `StatusChip` 统一 `24px` 高与 `tabular-nums`，正向状态仅图标着绿、待核验为虚线边 + 虚环图标；`ProgressBar` 支持顶部标签与读数行、`thin` 4px、告警/危险态和 `segments` 分段；`RarityIcon` 以双主题 `RARITY_ICON_ONE..FIVE_BG/BORDER/INK` 绘制 1–5 星扁平图标槽位（尺寸常量 `RARITY_ICON_SMALL/MEDIUM/LARGE/HERO`，占位与真实图片共用同底色，必带可访问标签），`ability` 模式改用高对比 `ABILITY_ICON_BG/BORDER/INK` 承载透明底白色线稿能力图标，角色/武器/圣遗物/物品图标统一复用 |
| 分隔线与开关选中态 | `Hairline` / `ToggleSwitch` / `SwitchRow` | `Hairline` 提供 `1px BORDER` 水平/垂直发丝分隔线（更新设置与状态操作、列表行间等）；统一开关尺码与无障碍状态；选中态只用 `navActiveBg` / `navActiveInk` 表面 |

### 筛选工具栏原语与迁移门禁（#330 Phase 1 + Phase 2 Batch 0）

- **原语组合**：筛选工具栏统一写为 `ToolbarCard`（成就/已拥有角色）或 `FilterBar`（背包紧凑变体）→ 左 `ToolbarGroup`（状态分段、筛选芯片、内联字段）+ 右 `ToolbarGroup align="end"`（搜索、`Button variant="ghost" size="xs"` 重置、只读摘要/批量动作）。`ToolbarCard` 负责卡片底、`1px BORDER`、`6px` 圆角与内边距 `10px 14px`（`FilterBar` 为 `10px 12px`）；`ToolbarGroup` 内子项 `align-items:center`、`gap 8px`，右侧组以 `margin-left:auto` 贴右，整体窄屏换行但不产生孤立第二行芯片。
- **文本与控件规格**：工具栏内标签使用 `InlineField` `12px`/`500`/`MUTED_INK`；选择器与输入框使用共享 `size="sm"`（`32px` 高 / `12px` 字）；芯片使用共享 `FilterChip`（可选 `icon`；祈愿 W-06 透明 pill 用 `variant="pill"`，对应 `.gg-pill-btn` `28px` 高 / `10px` 横内边距 / `13px`/`400` `MUTED_INK` / 选中 `navActiveBg` + `navActiveInk` + `1px BORDER` + `500` / 非选中悬停 `navHoverBg` + `INK`）；重置使用 `Button ghost xs`，设计 `.gg-btn.is-sm` 动作使用 `Button size="sm"`（`28px` 高 / `10px` 横内边距 / `13px`/`500` 字，既有 `md`/`xs` 不回归）。设计稿中的 `10/12/13/14/5/6px` 测量值集中在 [ui/design/spacing.ts](ui/design/spacing.ts) 的 `TOOLBAR_*`（含 `TOOLBAR_PILL_*`）/ `FILTER_BAR_*`（含 `FILTER_BAR_SEARCH_WIDTH_220`）/ `CHIP_*` / `BUTTON_XS_*` / `BUTTON_SM_*` / `INLINE_FIELD_GAP` token，业务页不得再写字面量。
- **静态门禁与 allowlist**：`scripts/check-static.ps1` 规则 8 禁止业务页继续裸用 `PageToolbar`、工具栏块内堆叠 `CompactField`、以及页面自写 `*Toolbar*` / `*FilterBar*` / `*Chip*` 组件或 `chipStyle`/`toolbarStyle` 样式；未迁移页面按文件登记在脚本内的 Phase 1 allowlist，Phase 2 每完成一页即删除一条，最终清空。现有逐页审计、共享原语缺口与 Phase 2 批次见 [docs/design/filter-toolbar-audit.md](docs/design/filter-toolbar-audit.md)。
- **契约与黄金截图**：共享原语契约在 `tests/.fixture/tsx-toolbar-primitives.test.tsx`（覆盖 `.chip`、`.gg-pill-btn` pill、`Button sm/xs`、`FILTER_BAR_SEARCH_WIDTH_220`），成就页 1920×1280 几何与文案契约在 `.windows/achievements-redesign.test.tsx`；成就页 1920×1280 浅/深黄金基线位于 `tests/screenshots/golden/achievements/`，用 `./scripts/check-ui-golden.ps1`（自动枚举 `tests/screenshots/golden/<page>/<page>-{light,dark}.png` 并调用 `capture-ui.ps1 -Seeded` 对比，支持 `-Page <page[,page]>` / `-UpdateBaseline` / `-MaskRegion x,y,w,h`）重复执行像素/区域 diff；后续批次只需提交新的 `<page>/` 基线目录即可接入。

### 高频复合模式规范与待收敛原语

1. **页签（Tabs）**：内容区顶层分页签采用横向排布，当前激活项以加粗文字 + 精细 `2px` `accent` 底部下划线指示条（无轨道框、`0ms` 即时切换；互斥选项组改用抬升滑块的 `SegmentedControl`）标识；页签状态保存在页面信号中，不引入新的 Rust 视图原语。
2. **数据表格（Table）**：表头使用 `12px` 半粗文字、`36px` `TABLE_HEADER` 高度，数值/时间/抽数列右对齐并设置 `fontVariant: ["tabular-nums"]`，紧凑行高 `38px`；排序与筛选状态必须显式可见且可一键重置；筛选/翻页后按领域主键保留当前选中项；行选中仅用 `navActiveBg` / `navActiveInk` 表面（严禁左竖条）；超长表格（祈愿记录、背包、成就）保留现有 `List` 异步虚拟长表实现，优先由 Rust 侧分页投影，窄窗下允许内部横向滚动。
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
| **中频（数十次/天）** | 按钮与列表行悬停浅底（≤ `120ms`）、按压微缩（`120ms`）、开关切换（指针 `150ms` / 键盘 `0ms`） | **≤ 160ms** 克制微反馈（只动色彩洗白或 `scale(0.97)`） |
| **偶发浮层与布局变化** | 高危 `ConfirmDialog`、触发源 Popover/Tooltip、Toast、用户主动收起侧栏 | **150–250ms**（弹窗/抽屉/Toast 例外上限 `350ms`，绝不超过 `400ms`，退场快于进场） |
| **罕见 / 首次时刻** | 首次初始化引导、关键完成里程碑反馈 | 可克制点缀，仍遵守时长上限与 `reduce_motion()` |

### 2. 时长、缓动与物理硬约束

- **常量单一事实来源**：全部时长、缓动曲线与弹簧统一定义在 [ui/design/motion.ts](ui/design/motion.ts)（`MOTION_*`、`EASE_OUT_STRONG` / `EASE_OUT_SOFT` / `EASE_IN_OUT`、`SPRING_DISCLOSURE` `{ stiffness: 420, damping: 41, mass: 1 }`、`SPRING_DRAG_SETTLE` `{ stiffness: 360, damping: 35, mass: 1 }`），业务与共享原语不再写散落字面量。
- **常规 UI `< 300ms`**：悬停着色 ≤ `120ms`（`MOTION_HOVER_MS`），按压反馈 `120ms`（`MOTION_PRESS_MS`，`Button` / `AlertBanner` 的 `transitionProperty` 显式含 `transform`），Tooltip/小 Popover `160ms` 进 / `120ms` 出（`scale(0.96)` + 触发源 `6px` 位移；Tooltip 首显延迟 `150ms`，原生同组悬停宽限 `300ms`），确认弹窗/抽屉 `200ms` 进 / `150ms` 出（抽屉 `220ms` 进 / `150ms` 出），Toast `180ms` 进 / `140ms` 出；例外上限 `350ms`，绝不超过 `400ms`，退场必须快于进场。
- **禁用 `ease-in`**：进场与退场统一使用 `ease-out`（`EASE_OUT_STRONG = cubic-bezier(0.23, 1, 0.32, 1)` 或 `EASE_OUT_SOFT = cubic-bezier(0.22, 1, 0.36, 1)`）；同屏位移与列表重排用 `ease-in-out` 或 `SPRING_DISCLOSURE` 临界阻尼；悬停着色用 `ease`；持续进度条用 `linear`。
- **物理真实与 GPU 通道**：禁用 `scale(0)`（最小 `0.95`/`0.96`）、禁用 `box-shadow` / `drop-shadow` 与 `transition: all`——浮层统一从 `scale(0.96) + opacity: 0` 起步；Popover/SelectControl 锚定触发源角落并保留 6px 位移；居中弹窗保持居中；只动画 `opacity`、`transform` 与颜色令牌（侧栏折起、`Collapsible(reveal)` 与祈愿卡池重排等明确用户操作除外）；`ConfirmDialog` / `ContentDialog` / `ModalDialog` 一律 `Dialog animation="none"` + `createMotion` 可打断反向；全局响应 `reduceMotion()`（全部退化为 `0ms` 即时切换），时长与守卫见 [ui/design/motion.ts](ui/design/motion.ts) 与 [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md)。

### 3. 工作台基线 Motion Inventory

新增或改版包含动效/浮层的页面前，须先在本表（或对应 Spec）登记条目并通过频率闸门；完成时在真实窗口与 `reduce_motion()` 下逐行核验：

| 交互 / 状态变化 | 频率 | 闸门判定 | NSH 实现与参数（含退场） | `reduce_motion()` | 现状 |
|---|---|---|---|---|---|
| 左侧主导航、一级下划线页签、筛选芯片与数据表切换 | 100+/天 | `0ms`（高频即时） | 无动效，直接切换 `NAV_ACTIVE_BG` / 选中表面；`PageTabs` 仅悬停浅底 `120ms` 且守卫 `reduceMotion()`；`FilterChip` / `DataTable` 选中与排序即时 | 即时切换 | 已满足（`0ms`） |
| 键盘焦点移动、`Esc`/`Enter` 触发 | 键盘路径 | `0ms`（严禁动效） | 无动效，`FOCUS_RING` 即时绘制或关闭；键盘触发的 `ToggleSwitch` 与卡池 `←/→` 排序 `0ms` | 即时切换 | 已满足（`0ms`） |
| 数据表格、祈愿与成就统计刷新 | 功能数据 | `0ms` | 无波浪重播或闪烁入场，数值变更直出 | 即时切换 | 已满足（`0ms`） |
| 按钮 / 导航项 / 列表行悬停 | 数十次/天 | `<= 120ms` 微反馈 | 背景过渡到 `*_HOVER_BG`（`MOTION_HOVER_MS = 120ms`），不放大卡片；侧栏导航保持 `0ms` | 即时切换 | 已实现（`button_surface` / `card_button` / `selectable_button` / `icon_button` 已接 `MOTION_HOVER_MS` 并守卫 `reduceMotion()`） |
| 主/次/危险/图标按钮按压反馈 | 数十次/天 | `120–160ms` | 整按钮 `scale(0.97)`（图标按钮 `0.95`），`MOTION_PRESS_MS = 120ms`，`transitionProperty` 含 `transform`（`Button` / `AlertBanner` 已补） | `scale(1.0)` 即时响应 | 已实现（全部守卫 `reduceMotion()`） |
| 侧栏展开 ↔ 仅图标收起（`212 ↔ 72px`） | 偶发 | 仅用户手动触发时过渡 | `AppShell.toggleSidebar()` 单次 `LayoutAnimation.configureNext`（`MOTION_LAYOUT_MS = 200ms` `easeInEaseOut`）；无视口自动折起 | `0ms` 即时跳变 | 已实现（`ui/shell/AppShell.tsx` 守卫 `reduceMotion()`） |
| 高危确认弹窗（`ConfirmDialog`） | 偶发 | `200ms` 进 / `150ms` 出 | `Dialog animation="none"` + `createMotion` 居中 `scale(0.96) -> 1.0` + `opacity`（`MOTION_DIALOG_ENTER_MS/EXIT_MS`），中途可打断反向；`ContentDialog` / `ModalDialog` 同源 | `0ms` 即时显隐 | 已实现（`MotionDialog` 守卫 `reduceMotion()`） |
| Tooltip / Popover / 菜单浮层 | 偶发 | `160ms` 进 / `120ms` 出 | Tooltip 首次延迟 `150ms`、原生 `300ms` 同组宽限（`startingStyle`/`endingStyle` 4px + `scale(0.96)`）；共享 `Popover` 基于 `Overlay` 从触发源锚点 `6px + scale(0.96)` + `opacity` 进出（`MOTION_POPOVER_ENTER_MS = 160ms` / `EXIT_MS = 120ms`）；`SelectControl` / `DisclosureSection` 箭头 `150ms` 旋转 | `0ms` 显隐 | 已实现（`Popover`、`SelectControl`、`Tooltip` 可打断反向并守卫 `reduceMotion()`） |
| `SelectControl` 下拉菜单 | 偶发 | `160ms` 进 / `120ms` 出 | `Overlay` + `createMotion`：锚定触发源 `6px` 位移 + `scale(0.96) -> 1` + `opacity`，选择/`Esc` 后快速退场，连续开关从当前值打断反向 | `0ms` 即时显隐 | 已实现（`ui/design/components/SelectControl.tsx` 守卫 `reduceMotion()`） |
| 成就详情 `368px` 抽屉 | 偶发 | `220ms` 进 / `150ms` 出 | `createMotion`：`translateX(28px -> 0)` + `opacity`（`MOTION_DRAWER_ENTER_MS/EXIT_MS`），连点/`Esc` 从当前值打断反向；遮罩 `opacity` 同步 | `0ms` 即时显隐 | 已实现（`AchievementDrawer` 守卫 `reduceMotion()`） |
| `DisclosureSection` / 就地展开（更换目录、多阶段成就） | 偶发 | 临界阻尼弹簧 | `Collapsible(reveal, revealSpring = SPRING_DISCLOSURE {420, 41, 1})` 高度弹开并推动下方内容，零回弹；多阶段成就与游戏目录更换共用 | `0ms` 即时跳变 | 已实现（`DisclosureSection` / `GamePage` / `AchievementsPage` 守卫 `reduceMotion()`） |
| 祈愿 4 卡池拖拽排序 | 偶发 | 跟手 1:1 / 临界阻尼让位 | `pan={{ x, y }}` + `PanResponder` 抓哪跟哪不跳中心；跨中线兄弟卡 `SPRING_DISCLOSURE` 让位；松手 `SPRING_DRAG_SETTLE {360, 35, 1}` 携带初速 `velocity` 顺滑收敛；键盘 `← / →` 保持 `0ms` | `0ms` 直接落位 | 已实现（`WishesPage` 守卫 `reduceMotion()`） |
| `Toast` 非对称退场 | 偶发 | `180ms` 进 / `140ms` 出 | `createMotion`：`opacity` + `translateY(8px -> 0)` + `scale(0.97 -> 1)` 入场，`MOTION_TOAST_EXIT_MS = 140ms` 快速退场，可中断反向 | `0ms` 即时显隐 | 已实现（`ToastStack` 守卫 `reduceMotion()`） |
| 长任务 / 抓取 / 下载进度反馈 | 持续状态 | 明确进度语义 | `progress_bar` 宽度按真实进度更新（`linear`）或简洁状态文案内联更新，不使用全屏闪烁动效 | 静态文本与确定条直显 | 静态宽度直显，无过渡动画 |

---

## 08 AI 编写、评审核验分工与验证闭环（Rules for Agents）

| 规则 | 要求（✓ DO / × DON'T） | 把关层级 |
|---|---|---|
| 颜色单源 | 只使用 [ui/design/tokens.ts](ui/design/tokens.ts) 的 `p()` 语义令牌；禁止在业务 TSX 硬编码十六进制/`rgb()`/`hsl()` 颜色（`ui/design/tokens.ts` 的调色板定义除外） | `scripts/check-static.ps1` 自动门禁 |
| 间距与圆角 | 间距/内边距严格走 `4px` 网格（`0/1/2` 仅边线/微调）；容器圆角 ≤ `6px`（仅 `2/4/6` 常量与 `2/6` 字面量）；胶囊 `999` 仅限 `ui/design/components/` 共享原语 | `scripts/check-static.ps1` 自动门禁（拦截非 4px 间距、超 6px 圆角与共享原语外胶囊）+ 截图审校 |
| 选中态 | 选中只用 `navActiveBg` / `navActiveInk` 表面表达；禁止前缘竖条/单侧边框；声明 `selected` 无障碍状态 | 代码评审 + 截图审校 |
| 字号与排版原语 | 只使用 `30 / 20 / 16 / 14 / 13 / 12 / 11px` 7 档字号常量；数字与统计列使用 `fontVariant: ["tabular-nums"]`，中文不用负字距 | `scripts/check-static.ps1` 自动门禁（TSX 字号白名单与伪图标）+ 代码评审（等宽数字与字距） |
| 键盘与模态安全 | 所有按钮复用 `Button` / `IconButton` 等共享原语；高危弹窗复用 `ConfirmDialog`，内容弹窗复用 `ContentDialog` / `ModalDialog`；`Enter`/`Esc` 默认取消并归还焦点 | `scripts/check-static.ps1` 自动门禁（禁业务 TSX 直接 `AlertDialog` / `Dialog`）+ [.windows/*.test.tsx](.windows) Windows 键盘合同测试 |
| 对比度与非文本可见性 | 双主题文本/徽标 WCAG AA ≥ `4.5:1`，焦点环/开关/进度/状态点 WCAG 1.4.11 ≥ `3.0:1` | `ui/design/tokens.ts` 调色板审校 + 双主题真实截图 |
| 视口、防拉伸与限宽 | 弹性节点加 `flex: 1, minWidth: 0` / `flexWrap: "wrap"`；一级内容走 3 档居中 `CONTENT_*_MAX_WIDTH`（`1120/1440/1600`），覆盖 `760×600` 最小窗口、`1040×720` 中间测试视口与 `1920×1280` 默认宽屏；按钮不横向撑满行，输入框按语义限宽；玩家文案无内部技术词 | `App.test.tsx` 多宽窄/双主题断言 + `.windows/*.test.tsx`（含宽屏限宽契约）+ 真实截图 |
| 防错原语与渐进披露 | 主/危险按钮使用 `Button variant` / `ConfirmDialog destructive`；明细/日历/历史列表默认折叠（`DisclosureSection`）；空闲态不渲染占位横幅；列表条目遵守 3 级字号层级 | `scripts/check-static.ps1` 自动门禁 + 代码评审 + 截图审校 |
| 零注释性文案 | 禁止复述型副标题、控件说明书、实现细节泄露与说教型空态；空态只保留简洁原因 + 唯一主 CTA；`ConfirmDialog.description` 仅限高危后果/数据保留说明；`crates/workbench` 桥接用户文案同步遵守 | `scripts/check-static.ps1` 零豁免文案门禁（含 `-SelfTest` 正反用例）+ `App.test.tsx` 技术词检查 + Design Review 必检项 |
| 动效与频率闸门 | 编码前更新 Motion Inventory 并过频率闸门；禁键盘/高频动画、禁 `ease-in`、禁 `scale(0)`、常规 `< 300ms`、尊重 `reduceMotion()` | [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md) 评审与清单检查 + 真实截图/交互验证 |
| UX 五态与视觉审校 | 单屏主按钮 ≤ 1；五态完整无假零值/无重复状态行；运行 `./scripts/capture-ui.ps1 -Seeded -Page <page>` 导出真实渲染图并逐张审校 | 人工 / 评审检查 + `./scripts/capture-ui.ps1 -Seeded`（注入隔离夹具数据后按 `1920×1280` 输出浅/深双主题两视图截图） |

### 四步组件与页面核验闭环

每次涉及 `ui/` 或 `ui/design/` 联动 `crates/workbench/src/` 原生桥接的界面改动，均须走完以下核验闭环（仅跑无头单测不能证明视觉排版正确；完整快检与合并前全量验收命令见 [AGENTS.md](AGENTS.md)）：

1. **静态门禁**：`./scripts/check-static.ps1`（零豁免拦截 TSX 颜色/字号/间距/圆角/伪图标逃逸、业务 TSX 直接 `AlertDialog`/`Dialog`、注释性/实现泄露玩家文案、架构分层与文档断链；离线自测 `./scripts/check-static.ps1 -SelfTest` 覆盖正反用例）。
2. **类型与桥接单测**：`nsh check` 与 `cargo test --locked --workspace --lib`（Rust/TSX 类型检查、`genshin-go/native` 桥接投影、核心领域与夹具契约）。
3. **TSX 交互契约**：`nsh test` 与 `.windows/*.test.tsx`（覆盖 `760×600` 最小窗口、`1040×720` 中间测试视口、`1920×1280` 默认宽屏、双主题、键盘默认取消/焦点归还、玩家文案与 `testId` 稳定性；所有测试使用隔离 `GENSHIN_GO_DATA_DIR` / `APPDATA`）。
4. **真机宽屏双主题有数据截图与清单收口**：`./scripts/capture-ui.ps1 -Seeded -Page <page>` 输出 `<page>-light.png`、`<page>-dark.png` 两张 `1920×1280` 截图（双主题；脚本校验截图比例、纯黑帧、页面限宽/居中与浅/深主题亮度关系；涉及侧栏收起、错误/降级或交互后状态时另行截图核验），对照本文档逐组执行 [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md) 的 `Accessibility checklist`、`Finishing checklist`、`Design review checklist` 与 `motion-gate` 检查。

---

## 应用图标

- **使用版本**：`agy-final-1`，老板于 2026-12-10 选定（agy 生成）。设计为紫蓝渐变圆角底 + 金色星环 + 白发蓝眼吉祥物，不重绘、不裁剪星环。
- **权威源**：`docs/design/icons/app-icon-source.png` 是唯一权威设计源图（1024×1024 原图归档）；`docs/design/icons/app-icon-master.png`（683×683）是处理后母版；`docs/design/icons/app-icon.ico` 与 `app-icon-16.png`、`app-icon-24.png`、`app-icon-32.png`、`app-icon-48.png`、`app-icon-64.png`、`app-icon-128.png`、`app-icon-256.png` 是导出物，禁止手工编辑，改设计替换源图后重新导出。文件构成、处理方式与导出命令见 [docs/design/icons/README.md](docs/design/icons/README.md)。
- **导出规则**：紧裁紫色圆角底至方框（不裁星环）；圆角外必须透明，不得带深色展示底或白底（避免黑角/白角）；边缘去混色并外延透明区前景色，缩放后不得有深色描边；ico 至少含 16 / 24 / 32 / 48 / 64 / 128 / 256。全部由 `docs/design/icons/export-icons.ps1` 从源图自动生成。
- **接入位置**：开发运行与打包 exe 图标均由 `nsh.json` 的 `"icon"`（指向 `app-icon-master.png`）驱动；仓库不再保留独立 Rust `main.rs` 入口。
- **换图标同步清单**：替换 `app-icon-source.png` → 运行 `export-icons.ps1` → 确认 `nsh.json` 的 `"icon"` 仍指向母版 → 重新打包并确认产物 exe 带图标（PowerShell `[System.Drawing.Icon]::ExtractAssociatedIcon`）→ 更新本节与 `docs/design/icons/README.md` 的版本与日期。
