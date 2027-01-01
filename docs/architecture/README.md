# 架构总览与防复发护栏索引

本文件是 Genshin-Go 架构评审（C1–C9）与软件工程/AI agent 防复发护栏的总入口。修改相关领域前按下表先读权威文档，再按“能否复用共享 module / 是否已有 guard”实现；`AGENTS.md` 只保留触发关键词与指针。

## 按触发关键词进入

| 改动触发 | 先读权威文档 | 唯一 seam / 共享 module |
| --- | --- | --- |
| 图标、图片槽位、`IconRef`、`ImageCache`、`iconLoader` | [icon-pipeline.md](icon-pipeline.md) | `crates/workbench/src/icon_bridge.rs`、`ui/iconLoader.ts` |
| 原生响应式桥接、`subscribe`/`unsubscribe`、Notice/tone、`native-store` | [reactive-bridge.md](reactive-bridge.md) | `crates/workbench/src/reactive_bridge.rs`、`ui/shell/native-store.ts`、`ui/shell/native-stores.ts`、`ui/design/tone.ts` |
| profile / planner / growth 桥接、缓存键、修订通知、`DataRevision` | [profile-domain.md](profile-domain.md) | `crates/workbench/src/role_data.rs`、`profile/cache.rs`、`inventory/analysis.rs` |
| `genshin-go/native` 字段/类型、`#[derive(JsObject)]`、生成 `.d.ts` | [native-bridge-typing.md](native-bridge-typing.md) | Rust `#[derive(JsObject)]`、`types/genshin-go-native.d.ts` |
| 圣遗物快照、`artifacts_json`、属性投影、`local_db.rs`、领域 SQL | [artifact-model.md](artifact-model.md) | `crates/core/src/inventory/snapshot.rs`、领域 store `ReadTx`、`genshin-data::keys` |
| 背包页面状态、筛选器、`linkedSignal`、`InventoryWorkspace` | [inventory-workspace.md](inventory-workspace.md) | `ui/inventory/workspace.ts` 的 `QueryState`、`InventoryWorkspace.tsx` |
| 米游社 `daily_note` / `game_record` / 社区签到、协议版本、请求头、`device_fp`、失败诊断 | [miyoushe-record-client.md](miyoushe-record-client.md) | `crates/core/src/miyoushe/record_client.rs` |
| 测试分层、夹具、`.windows`、根 `*.test.tsx` | [testing-seams.md](../agents/testing-seams.md) 与 [ADR-0005](../adr/ADR-0005-production-test-isolation.md) | `WorkbenchDriver`、`tests/.fixture`、`feature = "fixture"` |
| 跨域角色数据修订通知 | [0008-role-data-notifications.md](../adr/0008-role-data-notifications.md) | `RoleDataChanges` / `RoleDataRevisions` |
| 新增 trait/`dyn` adapter、重导出文件、共享测试夹具、核心读查询 / 删除零收益抽象（C9） | [seams.md](seams.md) 与 [seam-review-checklist.md](../agents/seam-review-checklist.md) | 真实变化点/可替换测试 adapter；`crates/artifact-engine/src/test_support.rs` 的 `FakeCatalog`；按 id 主键/索引查询 |

## C1–C9 收口矩阵

| 候选 | 票 | 主题 | 权威文档 / ADR | 自动护栏 |
| --- | --- | --- | --- | --- |
| C1 | #337 | 统一官方图标解析与缓存 | [icon-pipeline.md](icon-pipeline.md) | `scripts/check-architecture.ps1` C1 + `icon_bridge/tests.rs` + fixture TSX |
| C2 | #338 | 原生响应式发布与 TSX 订阅生命周期 | [reactive-bridge.md](reactive-bridge.md) | `scripts/check-architecture.ps1` C2 + `reactive_bridge.rs` architecture guard |
| C3 | #339 | Profile 门面、修订矩阵与缓存所有权 | [profile-domain.md](profile-domain.md)、[ADR-0008](../adr/0008-role-data-notifications.md) | `scripts/check-architecture.ps1` C3 + `profile/architecture_tests.rs` |
| C4 | #340 | 强类型 JsObject 契约与生成类型 | [native-bridge-typing.md](native-bridge-typing.md) | `scripts/check-architecture.ps1` C4 + `./scripts/check-native-types.ps1 -Check` + `bridge_typing_guard_tests` |
| C5 | #341 | InventoryWorkspace 与死代码清理 | [inventory-workspace.md](inventory-workspace.md) | `./scripts/check-dead-code.ps1`（由 `check-static.ps1` 调用） |
| C6 | #342 | 圣遗物快照模型与 `local_db` 分层 | [artifact-model.md](artifact-model.md) | `scripts/check-architecture.ps1` C6 + `crates/core/src/architecture_tests.rs` |
| C7 | #343 | 生产/测试隔离与根测试拆分 | [ADR-0005](../adr/ADR-0005-production-test-isolation.md)、[testing-seams.md](../agents/testing-seams.md) | `scripts/check-architecture.ps1` C7 + `lib.rs` / `tests/.fixture/lib.rs` 隔离测试 + `check-windows.ps1` 隐藏 `.windows` 阶段 |
| C8 | #344 | 米游社共享 `RecordClient` 与实例级 `device_fp`（#355 起社区签到共用） | [miyoushe-record-client.md](miyoushe-record-client.md) | `scripts/check-architecture.ps1` C8 + `record_client.rs` guard 单测 |
| C9 | #345 | 零收益透传重导出与单 adapter seam 清理 | [seams.md](seams.md)、[seam-review-checklist.md](../agents/seam-review-checklist.md) | `scripts/check-seams.ps1`（纯透传重导出/单实现 `dyn` trait/`read_preset` 主键 SQL 与查询计划）+ `scripts/check-dead-code.ps1`（零生产调用/已删除设计原语、Inventory 规模）；均已接入 `check-static.ps1` 与脚本离线自测 |

相关 ADR：[ADR-0005 生产测试隔离](../adr/ADR-0005-production-test-isolation.md)、[ADR-0008 角色数据通知](../adr/0008-role-data-notifications.md)、[0009 米游社通信](../adr/0009-miyoushe-communication.md)、[0014 百科资料包与数据包](../adr/0014-genshin-db-encyclopedia-and-data-pack.md)。

## 禁止模式、门禁与修复

各领域禁止模式、阈值与生成契约的唯一执行点是 `scripts/check-architecture.ps1`、`scripts/check-seams.ps1`、`scripts/check-dead-code.ps1`、`scripts/check-static.ps1` 及其架构文档；`scripts/check-static.ps1` 统一串联 C1–C9、`nsh check`、类型快照与文档链接检查。

失败时直接按脚本报错中的 `[类别] 文件:行号 … 修复：…` 定位对应架构文档与共享 module 修复，不要加 allowlist、删规则或跳过阶段。`check-architecture.ps1`、`check-seams.ps1`、`check-dead-code.ps1` 与 `check-static.ps1` 均支持 `-SelfTest` 离线验证规则正反用例；`check-windows.ps1` 的阶段与参数以脚本帮助和 `README.md` 为准。

## 生成命令与漂移门禁

任何 `genshin-go/native` 请求/响应字段或类型改动：

```powershell
nsh check
./scripts/check-native-types.ps1 -Sync
./scripts/check-native-types.ps1 -Check
```

`scripts/check-static.ps1` 在运行 `nsh check` 后立即执行 `./scripts/check-native-types.ps1 -Check`，因此 `types/genshin-go-native.d.ts` 过期会直接失败；`.nsh/types` 每次 `nsh` 命令自动刷新，没有单独的 `nsh types` 命令。禁止手改生成声明或受控快照。

## 审阅、模板与技能指针

- 审阅清单：[docs/agents/reviewer-checklist.md](../agents/reviewer-checklist.md)（机械检查 + 判断性标准）与 [docs/agents/seam-review-checklist.md](../agents/seam-review-checklist.md)。
- 并行开发与 worker spec 模板：[docs/agents/parallel-development-playbook.md](../agents/parallel-development-playbook.md) 与 [docs/agents/worker-spec-template.md](../agents/worker-spec-template.md)。
- 测试分层与门禁阶段：[docs/agents/testing-seams.md](../agents/testing-seams.md) 与 [seams.md](seams.md)。
- 技能索引：[.agents/skills/README.md](../../.agents/skills/README.md)、[ui-design-workflow](../../.agents/skills/ui-design-workflow/SKILL.md)（单一设计流程入口）、[nsh-design-guides](../../.agents/skills/nsh-design-guides/SKILL.md)、[nsh](../../.agents/skills/nsh/SKILL.md)、[rust-skills](../../.agents/skills/rust-skills/SKILL.md)、[genshin-go-ui-rules](../../.agents/skills/genshin-go-ui-rules/SKILL.md)。

## 维护规则

1. **发现新反模式先补规则再修票**：能机械判定的写入 `scripts/check-architecture.ps1` / `scripts/check-seams.ps1` / `scripts/check-dead-code.ps1`（同步 `-SelfTest` 与权威文档/本索引）；不能机械判定的写入 [reviewer-checklist.md](../agents/reviewer-checklist.md) 或 [seam-review-checklist.md](../agents/seam-review-checklist.md)。
2. **导航而非堆砌**：`AGENTS.md` 保持稀疏指针；细节只留在权威架构文档、ADR 与技能里，避免过期复制。
