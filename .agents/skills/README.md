# Genshin-Go UI/UX 设计方法 skills

本目录沉淀 Genshin-Go 的 UI/UX 设计方法（只读诊断 → 方向探索 → 高保真可交互 HTML 预览稿 → 定稿交接 → 1920×1280 实装截图验收与复核），供设计侧与开发侧直接加载。

> **定位与权威顺序**：本套 skills 是**设计阶段流程与验收细则补充**，与既有 `nsh-design-guides`、`nsh`、`rust-skills`、`capture-game-update`、`ui-design-workflow` 等 skill 共存。规范与验收标准的唯一权威仍是仓库根目录 [DESIGN.md](../../DESIGN.md)、[ui/design/tokens.ts](../../ui/design/tokens.ts)、[GLOSSARY.md](../../GLOSSARY.md) 与 [nsh-design-guides](./nsh-design-guides/SKILL.md)（含 [motion-gate.md](./nsh-design-guides/references/motion-gate.md)）；本套 skills 不另立色板或数值，发现规则或流程冲突时先上报 owner 裁决，不擅自合并改写。

## 技能清单

| Skill | 何时加载 |
| --- | --- |
| [uiux-design-method](./uiux-design-method/SKILL.md) | **总入口**：任何 UI/UX 设计、改版、评审、验收请求先读它，按阶段路由到下面的技能 |
| [uiux-page-audit](./uiux-page-audit/SKILL.md) | 页面只读诊断、源码/数据能力边界核查、2–3 套布局方向对比、派设计 worker（agy-helium） |
| [uiux-html-preview](./uiux-html-preview/SKILL.md) | 编写/修改高保真可交互 HTML 预览稿：`docs/design/shared/` 公共底座、审阅批注工具条、单文件打包、大改版 vs 小微调、归档索引 |
| [uiux-handoff-acceptance](./uiux-handoff-acceptance/SKILL.md) | 定稿交接给「Genshin-Go开发负责人」；对分支/实装截图做验收与复核，输出「通过放行」或「阻塞缺陷清单」 |
| [genshin-go-ui-rules](./genshin-go-ui-rules/SKILL.md) | 全站硬规则与权威顺序：有图必显、七元素图标、路线 B、米色+琥珀金浅色、令牌同步、动效频率闸门与优先级 |

### 与既有 skills 的分工

- 规范与验收清单唯一权威：[nsh-design-guides](./nsh-design-guides/SKILL.md)
- 实现侧方向卡 / 真实截图审计工作流：[ui-design-workflow](./ui-design-workflow/SKILL.md)
- TSX 与 NSH 原生开发：[nsh](./nsh/SKILL.md)、[rust-skills](./rust-skills/SKILL.md)
- 抓包更新维护：[capture-game-update](./capture-game-update/SKILL.md)
- 测试分层与生产隔离（何时 Rust 单测 / fixture / `WorkbenchDriver` / 真实窗口）：[docs/agents/testing-seams.md](../../docs/agents/testing-seams.md) 与 [ADR-0005](../../docs/adr/ADR-0005-production-test-isolation.md)
- 架构文档/护栏/失败修复总索引：[docs/architecture/README.md](../../docs/architecture/README.md)；审阅用 [docs/agents/reviewer-checklist.md](../../docs/agents/reviewer-checklist.md)，派工 spec 用 [docs/agents/worker-spec-template.md](../../docs/agents/worker-spec-template.md)
- Seam 存在条件、删除/保留决策与防复发（C9）：[docs/architecture/seams.md](../../docs/architecture/seams.md) 与 [docs/agents/seam-review-checklist.md](../../docs/agents/seam-review-checklist.md)；`codebase-design` 词汇（deep module / shallow facade / seam）作为设计/评审默认参考，禁止纯透传重导出、单实现 `dyn` trait 与重复测试夹具

若本套方法与既有流程 skill 出现直接冲突（例如预览稿/方向对比的载体选择），按下方权威顺序执行并列出冲突交 owner 裁决，不擅自覆盖既有 skill。

## 主流程

```
需求 / 页面改版 / 新页面
  └─ uiux-design-method（入口）
       ├─ 1. uiux-page-audit          只读诊断 + 方向探索 + 方向对比稿
       ├─ 2. uiux-html-preview        公共底座高保真稿 / 单文件打包 / 归档 docs/design
       ├─ 3. uiux-handoff-acceptance  定稿交接 → 开发实现 → 1920×1280 浅/深真实截图验收 → 复核
       └─ 贯穿：genshin-go-ui-rules   任何设计、验收、令牌/动效取舍先核对全站规则
小微调 / 审阅批注回传
  └─ uiux-html-preview（局部补丁档）→ uiux-handoff-acceptance（如涉及实装）
```

## 权威顺序（冲突时自上而下）

1. owner 最新拍板（聊天 / 待拍板项，如 Orca Needs you）
2. 仓库 `DESIGN.md`、`ui/design/tokens.ts`、`ui/design/components.tsx`、`GLOSSARY.md`
3. 仓库 `nsh-design-guides`（含 `references/motion-gate.md`）
4. 本套 skills 的流程与验收细则

规范与验收标准仍以仓库 `DESIGN.md` 为唯一权威，本套 skills 不另立色板或数值。发现规则冲突时先上报，不擅自合并改写。

## 仓库路径说明

- 所有路径均相对仓库根目录（仓库根从本文件是 `../../`，从 `.agents/skills/<name>/SKILL.md` 是 `../../../`）。
- `docs/design/` 是仓库内设计归档真源：`README.md` 索引、`sample-home.html` 活样板、`shared/` 公共底座、`tools/bundle-inline.mjs` 打包器、顶层 13 份最新定稿与 `archive/` 历史稿均随仓库维护，直接按仓库内相对路径使用与引用。
- 验收截图等临时产物放在仓库已忽略的 `.scratch/`（如 `.scratch/ui-verify/<issue>-<slug>/`）或仓库外临时目录，不提交进仓库。
- 背包页状态与异步请求架构见 [docs/architecture/inventory-workspace.md](../../docs/architecture/inventory-workspace.md)：新筛选器/背包功能必须扩展 `QueryState` 与共用 request guard，禁止新增孤立 `linkedSignal`、手写选中失效清单或恢复 `InventoryBrowser` 转发壳。
- 原生桥接强类型契约、NSH 生成类型与空白名单见 [docs/architecture/native-bridge-typing.md](../../docs/architecture/native-bridge-typing.md)：Rust `#[derive(JsObject)]` 单一事实源（achievements/encyclopedia/inventory/wishes/profile/planner/growth/icons 全量强类型），`nsh check` 生成 `.nsh/types/genshin-go/native.d.ts` 并同步 `types/genshin-go-native.d.ts`（`./scripts/check-native-types.ps1 -Sync` / `-Check`）；改桥接字段必须同步类型生成并过 `nsh check`/`tsc`，禁止新增返回 `Value` 的模块方法（guard 白名单为空）/浅层 `bridge.ts`/重复 DTO 或用 `as` 强转绕过。
- 原生桥接响应式发布与 TSX 订阅生命周期见 [docs/architecture/reactive-bridge.md](../../docs/architecture/reactive-bridge.md)：Rust 桥接统一经 `reactive_bridge` 发布纯快照，TSX 统一经 `native-store.ts`/`native-stores.ts` 订阅并共享壳层单订阅，Notice/tone 统一使用 `ui/design/tone.ts` 与 Rust `tone.rs`/`error_text.rs`。
- 圣遗物快照模型、事务边界与分层 guard 见 [docs/architecture/artifact-model.md](../../docs/architecture/artifact-model.md)：修改圣遗物/属性/快照或数据库读路径前必须复用一个 `inventory::snapshot` 解析 seam 与 `genshin-data::keys` 标签来源，禁止向 `local_db.rs` 写领域 SQL 或新增 `artifacts_json` 重复解析/影子模型；审阅 agent 检查单一解析入口、中文标签唯一来源与 `diff_snapshots` 单事务边界。
- Profile 领域拆分、修订矩阵与缓存所有权见 [docs/architecture/profile-domain.md](../../docs/architecture/profile-domain.md)：修改 `profile_bridge.rs`、`planner/bridge.rs`、`growth/bridge.rs`、`profile/cache.rs` 或 `inventory/analysis.rs` 前先核对修订表；缓存键必须显式纳入依赖的 `RoleDataRevisions`（含配装目标 `planner` 与资料包 `data`），资料包能力只用 `DataRevision` 不用 `bool`，禁止向 `profile_bridge.rs` 回堆 planner/growth 方法；审阅 agent 检查缓存键是否遗漏目标/数据修订、是否回退手工失效清单与桥接 SQL，并运行 `profile::architecture_tests` 与修订矩阵单测。

## 维护

- owner 新增/修改规则时，先更新 `genshin-go-ui-rules`（带日期），再同步受影响的阶段 skill 与仓库规范文档（如 `DESIGN.md`；并同步 `docs/design/README.md`）。
- 公共底座、打包器或仓库流程变化时，更新 `uiux-html-preview` 中对应命令与路径，并以 `docs/design/sample-home.html` 为活样板复核一致性。
