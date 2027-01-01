# 高保真 HTML 设计稿

Genshin-Go 各模块的 UI/UX 高保真交互预览稿归档索引。本目录只收录定稿与历史预览文件（均已随仓库纳入版本库跟踪；除 `inventory-uiux-review-v3.html` 武器类型筛选补齐「双手剑」笔误外，与原始文件字节一致），不替代规范文档；规范与验收按 [DESIGN.md](../../DESIGN.md)「权威来源与冲突仲裁」执行。

## 打开方式

- 全部为单文件离线 HTML，**双击即可在 Edge / Chrome 中打开**，无需联网、无需构建。
- 画布为真实 `1920×1280` 宽屏尺寸，支持**浅色 / 深色双主题**切换与**「适配宽度 / 100% 原始像素」**视图切换。
- 稿内各对比方案、状态与交互演示可在页面顶部控制条直接切换。

公共底座（`docs/design/shared/`）、页内审阅工具条、单文件打包（`docs/design/tools/bundle-inline.mjs`）与按批注局部补丁等操作说明统一维护在 [ui-design-workflow 高保真预览参考](../../.agents/skills/ui-design-workflow/references/html-preview.md)；活跃样板为 [sample-home.html](./sample-home.html)。

## 最新定稿一览

顶层目录收录各模块当前采用的 13 份最新定稿预览稿：

| 模块 | 预览稿 | 采用方案 | 关键定稿规则摘要 | 对应 Issue |
|---|---|---|---|---|
| 全站动效与手感 | [motion-feel-upgrade-v1.html](./motion-feel-upgrade-v1.html) | 统一动效方案 · 交互审计 | 按压微反馈、触发源锚定浮层与 Tooltip、可打断弹窗/抽屉、就地展开折叠、拖动排序临界阻尼弹簧归位、频率闸门 0ms 红线；`ui/design/motion.ts` 预设与 NSH 0.12.0 API 映射 | `#309` |
| 基础共享原语 | [primitives-shadcn-upgrade-v1.html](./primitives-shadcn-upgrade-v1.html) | 路线 B（ELY NSH Shadcn） | 步骤指示器、按钮族、开关与选择控件、状态徽标、输入框与下拉、进度条、对话框、浮层提示、页签折叠面板、表格指标格的统一原语对照 | `#299` / `#300` |
| 首页 Home | [home-uiux-plan-c-v3.html](./home-uiux-plan-c-v3.html) | 方案 C · v3 | 通知中心、游玩时间、每日签到、当前数据空间、圣遗物预设与游戏内代理 | `#297` |
| 首页实时便签 | [home-daily-note-v1.html](./home-daily-note-v1.html) | 方案 1 · v1 | 首页常驻实时便签与详情；**实时便签「砺行修远常驻绝不隐藏」** | `#310` |
| 账号管理 Account | [account-uiux-plan-b-v5.html](./account-uiux-plan-b-v5.html) | 方案 B · v5 | 米游社授权、数据概览、游戏 UID 数据空间、社区与游戏签到；含 `#0118` 步骤点 | `#298` |
| 游戏管理 Game | [game-uiux-plan-a-v2.html](./game-uiux-plan-a-v2.html) | 方案 A · v2 | 定位已有游戏目录、全新下载国服官服、游玩时间、增量更新、校验并修复游戏文件；修复目录失效重复警告 | `#301` |
| 祈愿分析 Wishes | [wishes-uiux-review-v3.html](./wishes-uiux-review-v3.html) | 参考图优化版 · v3 | 拖动排序、大图行高与 `up!` 卡片；四池切换、抽卡明细、清空确认与 UIGF 导入归属 | `#302` |
| 已拥有角色 Profile | [profile-uiux-review-v3.html](./profile-uiux-review-v3.html) | 参考图与全配图 · v3 | 角色详情 3 排 + 5 列圣遗物；武器、天赋、养成与圣遗物全配图 | `#303` |
| 背包仓库 Inventory | [inventory-uiux-review-v3.html](./inventory-uiux-review-v3.html) | 方案 A · v3 | **武器/圣遗物无元素筛选**、**自定义带图套装下拉**、全配图 | `#304` |
| 成就管理 Achievements | [achievements-uiux-review-v2.html](./achievements-uiux-review-v2.html) | 方案 A · v2 | 三段式合辑工作台；**委托任务筛选使用显式布尔标记**（AC-06），安全 UIAF 导入 | `#305` |
| 游戏资料库 Encyclopedia | [encyclopedia-uiux-review-v1.html](./encyclopedia-uiux-review-v1.html) | 方案 A · v1 | 主从（master-detail）资料库工作台：分类筛选、条目列表与详情 | `#306` |
| 插件管理 Plugins | [plugins-uiux-review-v3.html](./plugins-uiux-review-v3.html) | 方案 A · v3 | 分栏控制台与自适应设置、启动加载记录与权限边界；**无插件搜索框、无占位图标框** | `#307` |
| 系统设置 Settings | [settings-uiux-review-v1.html](./settings-uiux-review-v1.html) | 方案 B · v1 | **方案 B 纯配置页，无占位图标框**；外观与界面、启动与窗口、数据与缓存、应用更新等分区 | `#308` |

## 历史归档

[archive/](./archive/) 收纳 16 份历史演进版本，保留全部早期探索，不丢失任何设计过程稿：

| 文件 | 说明 |
|---|---|
| [home-uiux-review-v1.html](./archive/home-uiux-review-v1.html) | 首页逐条优化与方案对比 v1 |
| [home-uiux-plan-c-v2.html](./archive/home-uiux-plan-c-v2.html) | 首页方案 C v2（去横幅 + 顶栏通知中心） |
| [account-uiux-review-v1.html](./archive/account-uiux-review-v1.html) | 账号管理诊断与对比 v1 |
| [account-uiux-plan-b-v2.html](./archive/account-uiux-plan-b-v2.html) | 账号管理方案 B v2 |
| [account-uiux-plan-b-v3.html](./archive/account-uiux-plan-b-v3.html) | 账号管理方案 B v3 |
| [account-uiux-plan-b-v4.html](./archive/account-uiux-plan-b-v4.html) | 账号管理方案 B v4（签到克制绿图标版） |
| [game-uiux-review-v1.html](./archive/game-uiux-review-v1.html) | 游戏管理诊断与方案对比 v1 |
| [wishes-uiux-review-v1.html](./archive/wishes-uiux-review-v1.html) | 祈愿分析逐条诊断与对比 v1 |
| [wishes-uiux-review-v2.html](./archive/wishes-uiux-review-v2.html) | 祈愿分析参考图骨架优化版 v2 |
| [profile-uiux-review-v1.html](./archive/profile-uiux-review-v1.html) | 已拥有角色诊断与对比 v1 |
| [profile-uiux-review-v2.html](./archive/profile-uiux-review-v2.html) | 已拥有角色参考图高保真 v2 |
| [inventory-uiux-review-v1.html](./archive/inventory-uiux-review-v1.html) | 背包仓库诊断与对比 v1 |
| [inventory-uiux-review-v2.html](./archive/inventory-uiux-review-v2.html) | 背包仓库去元素筛选 + 圣遗物套装筛选 v2 |
| [achievements-uiux-review-v1.html](./archive/achievements-uiux-review-v1.html) | 成就管理对比预览 v1 |
| [plugins-uiux-review-v1.html](./archive/plugins-uiux-review-v1.html) | 插件管理诊断与对比 v1 |
| [plugins-uiux-review-v2.html](./archive/plugins-uiux-review-v2.html) | 插件管理对比预览 v2 |

## 阶段性审计证据

- [filter-toolbar-audit.md](./filter-toolbar-audit.md)：`#330` 筛选 / 工具栏迁移的阶段性审计矩阵与批次记录，**仅作阶段性证据与追踪依据，不作为 agent 默认规则源**；现行 UI 规范与门禁以 [DESIGN.md](../../DESIGN.md) 与 `scripts/check-static.ps1` 为准。

> 规范与验收按 [DESIGN.md](../../DESIGN.md)「权威来源与冲突仲裁」执行；本目录仅作设计定稿与过程视觉参考存档；索引与归档一致性由 `scripts/check-design-index.ps1` 零豁免校验。
