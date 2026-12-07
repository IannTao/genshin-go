# 主题令牌映射（DESIGN.md 落地第一批）

- 规范来源：[DESIGN.md](../../DESIGN.md)（结构、圆角、字号、层级、间距、发丝边）
- 色相参考：`docs/genshin-go.fig`（绿灰底 + 翠绿主色），只用于**色相**微调，旧 `.fig` 的明度/色值不直接回填
- 现状差距索引：[fig-vs-app-style-gaps.md](fig-vs-app-style-gaps.md)
- 唯一令牌源：`crates/workbench/src/launcher.rs` 的 `AdaptiveColor` 常量区

本次改造按差距清单 Top 8 的第 1–7 项执行，第 8 项（四个页面骨架）不在本批。

## 1. 浅色令牌（旧 → 新）

| 令牌 | 旧值 | 新值 | 依据 |
|---|---|---|---|
| `PAPER`（页面底） | `#f4f5ef` | `#fafbfa` | DESIGN `Paper White #fafafa`，按 .fig 绿灰色相微调 1 点（A1、Top 1） |
| `SURFACE`（顶栏/侧栏） | `#f5f8f7` | `#fafbfa` | 与页面同色，靠 `1px BORDER` 区隔（A1、DESIGN 07） |
| `CARD`（卡片/输入） | `#fffef8` | `#ffffff` | 纯白卡片，去掉暖黄（A3、Top 1） |
| `BORDER`（发丝边） | `#dce4ea` | `#eaedeb` | DESIGN `Hairline #ebebeb`，取 .fig 绿灰色相（A3） |
| `INK`（标题/正文主层） | `#203832` | `#171717` | DESIGN `Obsidian`，去掉绿味（A4、Top 1） |
| `BODY_INK`（正文层，新增） | 无 | `#4d4d4d` | DESIGN `Charcoal`，补出正文与标题的明度差 |
| `MUTED_INK`（辅助/说明） | `#586e65` | `#666666` | DESIGN `Stone`（A4） |
| `ACCENT`（链接/状态/选中文字） | `#215b49` | `#297a3a` | DESIGN `Terminal Green`，不再当主按钮底色（A5、Top 1） |
| `PRIMARY_BG`（主操作底，新增） | 旧 `ACCENT #215b49` | `#171717` | DESIGN `Filled Black` 主操作（A5、Top 1/3） |
| `PRIMARY_INK`（主操作字，新增） | 白字 | `#ffffff` | 同上 |
| `CONTROL`（轻控件底） | `#e0e8da` | `#f1f3f2` | 轻中性底，替代 NSH `theme()` 灰块（B0、Top 2/4） |
| `TABLE_HEADER`（表头，新增） | NSH `theme().secondary` | `#f7f8f7` | 表头回到纸白中性阶（B8、Top 4） |
| `NAV_ACTIVE_BG`（选中浅底） | `#e1efea` | `#e4efe9` | 浅 tint，明度关系参考 .fig `#DEF0E9/#E1EFEA`，色相按终端绿（B3、Top 5） |
| `NAV_ACTIVE_INK`（选中文字） | `#136658` | `#297a3a` | 选中态用主色文字而非白字（B3、Top 5） |
| `NAV_HOVER_BG` | `#eaf4ef` | `#f3f5f4` | 中性微抬，不染绿（M5） |
| `TOOLTIP_BG / INK` | `#152822 / #f4f5ef` | `#171717 / #fafafa` | 反白配色收敛到 DESIGN 中性阶 |
| `DIALOG_BACKDROP` | `#263744` | `#171717`（叠加 `.opacity`） | DESIGN 07：中性半透明黑遮罩（A 节） |

## 2. 深色令牌（本批新建映射）

DESIGN.md 未定义深色。推导依据如下：

1. **底色与表面**取 `.fig` 深色帧的实测值（见差距清单第 1 节深色对照表）：页面 `#101720`、顶栏/侧栏 `#151F29`、卡片 `#17232D`、描边 `#304452`。这三层构成"页面 < 侧栏 < 卡片"的明度阶梯，符合 DESIGN.md "卡片比页底亮一档、层级靠发丝圈"的关系。
2. **文字**按 DESIGN.md 的明度阶梯反推：`INK #e6f0f5`（对 `#101720` ≈ 15:1）、`BODY_INK #b9c8d2`（≈ 9:1）、`MUTED_INK #a6b8c6`（≈ 6.5:1），三档均满足 WCAG AA。
3. **色相**只保留 `.fig` 的冷石板蓝（约 200°–210°）与 `Terminal Green` 一支，不引入第三套色相。
4. **主操作反转**：DESIGN.md 主操作是"近黑底白字"，深色下等价反转为"亮底深字"，取 `PRIMARY_BG #e8eef0` + `PRIMARY_INK #101720`；不再使用中间调深绿底白字（A5、Top 3）。

| 令牌 | 深色值 | 推导 |
|---|---|---|
| `PAPER` | `#101720` | .fig 深色页底 |
| `SURFACE` | `#151f29` | .fig 深色顶栏/侧栏，位于页面与卡片之间 |
| `CARD` | `#17232d` | .fig 深色卡片，比页面亮一档 |
| `BORDER` | `#304452` | .fig 深色发丝边 |
| `INK` | `#e6f0f5` | .fig 深色正文，对页底 ≥ 12:1 |
| `BODY_INK` | `#b9c8d2` | 由 INK 降一档，保持 AA |
| `MUTED_INK` | `#a6b8c6` | .fig 深色次级文字 |
| `ACCENT` | `#83dfc3` | .fig 深色翠绿，用于链接/选中文字/状态 |
| `PRIMARY_BG` | `#e8eef0` | 主操作反转后的亮底 |
| `PRIMARY_INK` | `#101720` | 亮底上的深字 |
| `CONTROL` | `#1b2733` | 卡片与描边之间的中性阶，替代 `#404040` 灰块 |
| `TABLE_HEADER` | `#1b2733` | 表头与控件同一中性阶 |
| `NAV_ACTIVE_BG` | `#1b332e` | .fig 深色选中的绿灰倾向，压暗后与卡片区分 |
| `NAV_ACTIVE_INK` | `#83dfc3` | 选中态用翠绿文字 |
| `NAV_HOVER_BG` | `#1a2530` | 冷石板蓝微抬 |
| `TOOLTIP_BG / INK` | `#ebebeb / #171717` | 深色下反转为亮底深字 |
| `DIALOG_BACKDROP` | `#000000`（叠加 `.opacity`） | 深色下纯黑遮罩；P0 豁免项 |

## 3. 组件与页面映射（对应差距编号）

| 改动 | 差距编号 | Top 8 |
|---|---|---|
| 全局色板 + 深色三件套 | A1–A5、B0 | 1、2 |
| 深色主按钮反转（`PRIMARY_BG/INK`） | A5、B1 | 3 |
| 次按钮白底 + 发丝边（`button()`） | B2 | 7 |
| 选中态浅 tint（`selectable_button` / `segment_button`） | B3、B4、F3、J1、L3 | 5 |
| 分段控件「轨 + 选中段」（`segmented_control`） | B4、F3、L3、H2 | 5 |
| 清除 `theme()` 中性灰（输入/表头/分组） | B0、B7、B8、E2、F4、G4、G5、J2 | 4 |
| 页头统一 30px + 13px 副标题 + 右侧操作区 | A7–A9、D2、E1、G1、H3、I3、J3、K2、L4 | 6 |
| 页内重复大标题降为 16px 区块标题 | D2、E1、H3、I3 | 6 |
| 卡片/按钮/输入圆角收敛到 6px | B10、M1 | — |
| 卡片统一 `CARD + BORDER` 边界 | M1、L2、G2、I1 | — |
