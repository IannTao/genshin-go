# 架构总览与防复发护栏索引

本文件是 Genshin-Go 架构评审（C1–C9）与软件工程/AI agent 防复发护栏的总入口。`AGENTS.md` 只保留触发关键词与指针；修改相关领域前按下表先读权威文档，再按“能否复用共享 module / 是否已有 guard”实现。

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

## 核心禁止事项（零豁免静态门禁）

- **图标**：禁止 `icon_bridge` 之外新增 `async fn icon` / `daily_note_icon`；业务桥接禁止 `ImageCache::open*`、`Placeholder`/`ImageCategory` 端点；UI 页面禁止 `iconPathCache`、图标 `Map<string, string | null>`、直接调用各桥接 `.icon` 或 `load*Icon`；删除 `ui/profile/icon_cache.ts` 不得复活。
- **响应式**：禁止手写 `ListenerSlot`/`BridgeSlot`/`revision.fetch_add`/`next_snapshot_revision`；禁止重复 `tone_key` 与 TSX tone 映射；禁止手写 `let delivered = false`；除 `native-stores.ts` 外禁止直接 `Native*.subscribe`；禁止恢复 `ui/shell/uid.ts` 与 `notifications.tsx` 死通知段。
- **Profile**：`profile_bridge.rs` ≤ 1900 行且 `NativeProfile` ≤ 32 方法；`planner/bridge.rs` ≤ 600 行且 `NativePlanner` ≤ 20 方法；`growth/bridge.rs` ≤ 1500 行且 `NativeGrowth` ≤ 8 方法；禁止 `data_present`/`data_available` 等 bool 数据能力标记、桥接 SQL/领域表名、`perf_metrics` 计数钩子，禁止向 `profile_bridge.rs` 回堆 `planner_`/`growth_`。
- **强类型契约**：`#[module]` 方法签名不得出现 `Value`；已迁移桥接生产代码不得使用 `serde_json::Value`；禁止 `ui/**/bridge.ts` 浅层包装与 `types.ts` 重复 DTO；受控快照必须与生成的 `.nsh/types/genshin-go/native.d.ts` 一致。
- **圣遗物 / local_db**：`local_db.rs` 不得出现业务 SQL、`serde_json` 与领域表名；`artifacts_json` 唯一解码在 `inventory/snapshot.rs`；禁止影子模型与 SQL `json_each`/`json_extract`；中文部位/词条标签唯一来源 `genshin-data::keys`。
- **生产隔离**：生产代码不得引用 `crate::fixture::`、`daily_note_fixture_images` 或携带夹具 Base64；`daily_note_fixture_images` 仅在 `cfg(any(test, feature = "fixture"))`，`seed_ui_fixture` 必须 `required-features = ["fixture"]`；默认/发布 feature 不得启用 `fixture`；夹具缓存预置只走 `ImageCache` 内部 API。
- **米游社**：`game_record` 与社区签到端点模块不得定义第二份 `APP_VERSION`/`USER_AGENT`/请求头/`HOST`/旧版本号/旧 UA，不得新增进程级 `OnceLock` 缓存；共享头/版本/DS2/实例级 `device_fp` 只维护在 `record_client.rs`，签到失败诊断必须脱敏并保留 `retcode`/`message`/时间。
- **Seam / 删除测试（C9）**：seam 只允许存在于真实第二变化点或可替换测试 adapter；禁止纯透传重导出文件、仅 1 个实现且无测试 fake 的 `dyn` trait、重复 `FakeCatalog`（`artifact-engine` 测试统一从 `test_support.rs` 引入）与「先按 UID 全量加载再内存过滤」的核心查询（按 id 必须参数化主键/索引 SQL + `EXPLAIN QUERY PLAN`/读取行数断言）；禁止恢复零生产调用或已删除的设计原语 `BodyText`/`StatusStrip`/`PageToolbar`，共享 `ui/design/components/*.tsx` 的每个导出原语必须有生产调用方。

## 生成命令与漂移门禁

任何 `genshin-go/native` 请求/响应字段或类型改动：

```powershell
nsh check
./scripts/check-native-types.ps1 -Sync
./scripts/check-native-types.ps1 -Check
```

`scripts/check-static.ps1` 在运行 `nsh check` 后立即执行 `./scripts/check-native-types.ps1 -Check`，因此 `types/genshin-go-native.d.ts` 过期会直接失败；`.nsh/types` 每次 `nsh` 命令自动刷新，没有单独的 `nsh types` 命令。禁止手改生成声明或受控快照。

## 门禁与失败修复指引

| 命令 / 阶段 | 覆盖 | 失败时怎么做 |
| --- | --- | --- |
| `./scripts/check-architecture.ps1`（由 `check-static.ps1` 调用） | C1–C8 架构适应度函数、文档/索引/AGENTS 指针 | 按输出中的 `[C# ...] 文件:行号 ... 修复：...` 定位对应架构文档与共享 module；不要加 allowlist 或删规则。`./scripts/check-architecture.ps1 -SelfTest` 验证规则正反用例 |
| `./scripts/check-seams.ps1`（由 `check-static.ps1` 调用） | C9 纯透传重导出、单实现 `dyn` trait、`read_preset` 主键 SQL/查询计划测试 | 删除透传重导出或改为直接引用源模块；为 `dyn` trait 补真实第二 adapter/测试 fake，或改具体类型/泛型；恢复 `READ_PRESET_SQL` 主键查询与 `EXPLAIN QUERY PLAN`/`metrics.rows` 测试；见 [seams.md](seams.md)、[seam-review-checklist.md](../agents/seam-review-checklist.md)，`-SelfTest` 可离线验证 |
| `./scripts/check-dead-code.ps1`（由 `check-static.ps1` 调用） | C5/C9 死代码、Inventory 规模、零生产调用导出原语、已删除原语（`BodyText`/`StatusStrip`/`PageToolbar`）回潮 | 按输出拆分/删除死代码；视 [inventory-workspace.md](inventory-workspace.md) 恢复薄入口与唯一 `linkedSignal`；删掉零调用或已删除设计原语并改用共享替代（见 [seams.md](seams.md)）；`-SelfTest` 可离线验证 |
| `./scripts/check-native-types.ps1 -Check`（由 `check-static.ps1` 调用，`-RunNsh` 可选） | C4 生成 `.d.ts` 与受控快照一致 | 运行 `nsh check`，再执行 `./scripts/check-native-types.ps1 -Sync` 并提交快照；见 [native-bridge-typing.md](native-bridge-typing.md) |
| `./scripts/check-static.ps1` | 格式、零宽字符、架构边界、C1–C9 护栏（architecture/seams/dead-code）、UI 规范、文案红线、隔离、版本、文档链接、`nsh check`、类型快照 | 按各阶段错误中的修复指引与文档链接处理；`-SelfTest` 离线校验文案/样式/工具栏/架构/seam/死代码/生成资产规则；`check-windows.ps1` 另有 seam 与死代码 `-SelfTest` 独立阶段 |
| `./scripts/check-windows.ps1 -Fast` | Rust Clippy + `cargo test --locked --lib`（含 Rust 架构单测） | 修复 Clippy 或对应 Rust 架构 guard/单测；不跳过 NSH 时补齐其他阶段 |
| `./scripts/check-windows.ps1` 全量 | 静态 + Rust + 脚本自测 + 根 `*.test.tsx` 逐文件隔离 + 夹具测试 + 根/夹具 `.windows/*.test.tsx` 串行隔离真实窗口测试 | 根 `*.test.tsx` 与 `.windows` 均按文件使用独立临时数据/APPDATA；`.windows` 过期契约按 [testing-seams.md](../agents/testing-seams.md) 修复或删除重复用例；长任务用 `scripts/run-blocking.ps1` 等待退出码 |

## 审阅、模板与技能指针

- 审阅清单：[docs/agents/reviewer-checklist.md](../agents/reviewer-checklist.md)（机械检查 + 判断性标准：第二份真相源、只测 helper、假 seam、缓存键漏 revision、bool 数据版本、删除测试/C9 seam 约束等）与 [docs/agents/seam-review-checklist.md](../agents/seam-review-checklist.md)。
- 并行开发与 worker spec 模板：[docs/agents/parallel-development-playbook.md](../agents/parallel-development-playbook.md) 与 [docs/agents/worker-spec-template.md](../agents/worker-spec-template.md)（含 C9 seam/删除测试必读项与报告字段）。
- 测试分层与门禁阶段：[docs/agents/testing-seams.md](../agents/testing-seams.md) 与 [seams.md](seams.md)。
- 技能索引：[.agents/skills/README.md](../../.agents/skills/README.md)、[nsh](../../.agents/skills/nsh/SKILL.md)、[rust-skills](../../.agents/skills/rust-skills/SKILL.md)、[genshin-go-ui-rules](../../.agents/skills/genshin-go-ui-rules/SKILL.md)。

## 维护规则

1. **发现新反模式先补规则再修票**：能机械判定的写入 `scripts/check-architecture.ps1` / `scripts/check-seams.ps1` / `scripts/check-dead-code.ps1`（并更新 `-SelfTest` 与对应架构文档/本索引）；不能机械判定的写入 [reviewer-checklist.md](../agents/reviewer-checklist.md) 或 [seam-review-checklist.md](../agents/seam-review-checklist.md)。
2. **替换而非堆叠**：重构必须删除被替代实现、旧测试与手写类型；worker 报告必须写明“删除了什么、加了什么护栏”。
3. **导航而非堆砌**：`AGENTS.md` 保持稀疏关键词指针；细节只留在权威架构文档、ADR 与技能里，避免过期复制。
