# 拥有角色 Profile 领域、修订 seam 与缓存所有权（C3 / #339）

`crates/workbench/src/profile_bridge.rs` 只保留拥有角色列表、详情投影与圣遗物预设的窄门面；规划器与养成计划是独立领域桥接 `NativePlanner` / `NativeGrowth`。所有读缓存共享同一套修订键与 `RoleSnapshotCache`，数据包状态用版本枚举 `DataRevision` 表达，不再使用 `data_present: bool`、外挂缓存清单或桥接内手工失效。

## 修订表（唯一失效来源）

`crates/workbench/src/role_data.rs` 的 `RoleDataRevisions` 为每个独立持久域持有单调 `Signal<u64>`；`RoleDataChanges` 只标记本次实际变化的域。缓存键只声明自己依赖的修订，禁止维护第二套失效清单。

| 修订 | 推进者 | 语义 / 典型缓存依赖 |
| --- | --- | --- |
| `roster` | 内置抓包同步（`capture/sync`）、角色/历史删除 | 已拥有角色清单；roster source、roster cards、detail、planner、growth dashboard |
| `inventory` | 背包导入/同步、历史删除 | 武器/圣遗物/材料快照；equipment、roster cards、detail、planner/resource、growth dashboard |
| `growth` | `NativeGrowth::save/delete`（成功时）、历史删除 | 养成计划 CRUD；profile counts、growth dashboard |
| `planner` | `NativePlanner` 目标/场景/资源/求解动作（`invalidate_planner_revision`） | 配装目标与规划状态；planner/resource 投影、`TriageCache` / `EnhanceCache`（目标修订） |
| `presets` | 预设新增/修改/删除、自动穿戴配置与执行（`AutoWearSession::notify_preset_automation_changed`）、规划器保存预设 | 圣遗物预设与自动穿戴；profile counts、detail 预设区、detail `ui_revision` 之外的预设状态 |
| `data` | `ProfileBridge::refresh_data_revision` 从 `Encyclopedia::revision()` 同步 | 资料包版本或可用性。类型为 `DataRevision::Unavailable` / `DataRevision::Pack(u64)`，禁止 `bool` 数据能力标记；驱动所有读取名称/图标/模板/标签的缓存 |
| `wishes` / `achievements` | 祈愿与成就同步、历史删除 | 既有账户概览/祈愿/成就页面，不参与 profile 读缓存键 |

`RoleDataStamp` 是一次性读取上述修订的不可变快照：`tracked_stamp()` 在响应式计算中注册依赖，`stamp()` 供命令/领域读取使用。`current_stamp()` 保存当前线程最近一次 stamp，供没有显式修订引用的既有缓存句柄读取（目前用于 `inventory/analysis.rs` 的 `TriageCache` / `EnhanceCache`）。

## 缓存所有权与依赖矩阵

`crates/workbench/src/profile/cache.rs` 的 `RoleSnapshotCache` 是共享只读缓存；调用方只提供显式键与 miss 时的构造函数。键相等即命中，修订变化自动 miss，无 `clear()` 或手工失效点。

| 缓存 | 所有者 | 键字段 | 依赖修订（变更即 miss） |
| --- | --- | --- | --- |
| roster source | `RoleSnapshotCache` | `uid`, roster_revision | `roster` |
| equipment | `RoleSnapshotCache` | `uid`, inventory_revision | `inventory` |
| roster cards | `RoleSnapshotCache` | `uid`, roster_revision, inventory_revision, data | `roster`, `inventory`, `data` |
| detail | `RoleSnapshotCache` | `uid`, identity, roster_revision, inventory_revision, presets_revision, data, ui_revision, proxy status/event_revision | `roster`, `inventory`, `presets`, `data`；另含选中/编辑/代理/刷新态 |
| counts | `RoleSnapshotCache` | `uid`, growth_revision, presets_revision | `growth`, `presets` |
| planner / 资源规划投影 | `RoleSnapshotCache` | `uid`, roster_revision, inventory_revision, planner_revision, data, planner_state_revision | `roster`, `inventory`, `planner`, `data`；`planner_state_revision` 覆盖动作中的瞬时状态变化（避免修订通知与状态写入之间缓存旧快照） |
| growth dashboard | `RoleSnapshotCache` | `uid`, roster_revision, growth_revision, inventory_revision, data, local_day | `roster`, `growth`, `inventory`, `data` |
| triage / enhance 分析 | `inventory/analysis.rs` 的 `ArtifactAnalysis`（`TriageCache` / `EnhanceCache`） | `uid`, `snapshot_id`, settings（triage）, `build_target_revision`（= `planner`）, `data_revision` | `planner`, `data`；`snapshot_id` 覆盖背包快照 |

- `data` 相关键使用 `DataRevision`；`Unavailable` 与 `Pack(0)` 也是不同键，首次解析资料包/热更新/回退都会得到新键。
- `profile_bridge.rs` 的 `ui_revision` 只在拥有角色页的瞬时交互（选中、编辑、穿戴、重命名等）变化时推进；它不驱动 planner/growth 缓存。
- Planner/Growth 通过 `ProfileBridge` 暴露的窄访问器（`database`、`active_uid`、`encyclopedia_data`、`revisions`、`snapshot_cache`、`with_planner`）复用同一实例和同一份 `RoleSnapshotCache`，不各自持有缓存。
- 统计查询（`counts`）经 `crates/core/src/profile_store.rs` 的 `LocalDb::load_profile_counts`（`ReadTx`）读取；桥接与 `local_db.rs` 均不得出现领域表名。

## 领域桥接边界与文件所有权

| 文件 | 职责 |
| --- | --- |
| `crates/workbench/src/profile_bridge.rs` | `NativeProfile` 窄门面（31 个方法）：订阅、角色列表/选中、预设编辑/穿戴/自动穿戴动作与 `ProfileChannel` 安装；持有共享 `ProfileBridge` 状态并暴露 planner/growth 所需访问器；模块契约均为 `#[derive(JsObject)]` 类型化响应（见 `profile/contracts.rs`） |
| `crates/workbench/src/profile/contracts.rs` | Profile 快照/详情/预设与请求的类型化 `#[derive(JsObject)]` 契约和边界转换；快照是 `ProfileChannel::Snapshot` 的强类型载荷 |
| `crates/workbench/src/profile/cache.rs` | `RoleSnapshotCache`、各缓存键结构与 `DataRevision` 驱动的命中/miss 逻辑；唯一缓存所有者 |
| `crates/workbench/src/profile/projection.rs` | 纯 JSON 投影（roster card、detail、weapon/artifacts/stats、preset card、editor、picker、wear）；无缓存/无数据库写 |
| `crates/workbench/src/profile/view.rs` | 跨投影/动作共享的纯视图状态结构（`EditorState`、`PickerState`、`WearState`、`DetailView`、`PresetCtx` 等） |
| `crates/workbench/src/planner/bridge.rs` + `planner/contracts.rs` | 独立 `NativePlanner` 模块（18 个动作）；把规划器/资源动作委托给 `planner.rs` 领域函数，经 `ProfileChannel` 发布共享快照并推进 `planner` 修订；保存预设时同时推进 `presets` 修订；请求与快照子结构为 `#[derive(JsObject)]` |
| `crates/workbench/src/growth/bridge.rs` + `growth/projection.rs` + `growth/contracts.rs` | 既有养成投影/计算 + 独立 `NativeGrowth` 模块（7 个方法）；dashboard 通过 `RoleSnapshotCache` 缓存，保存/删除成功时推进 `growth` 修订；桥接方法返回/接收强类型契约 |
| `crates/workbench/src/inventory/analysis.rs` | `ArtifactAnalysis` deep module：triage/enhance 计算与带目标/数据修订键的有界缓存；保持 `inventory/bridge.rs` 现有调用形态不变 |
| `crates/workbench/src/role_data.rs` | `RoleDataChanges` / `RoleDataRevisions` / `RoleDataStamp` / `DataRevision` 唯一修订 seam |
| `ui/profile/*` + `ui/shell/native-stores.ts` | TSX 直接消费生成声明并调用 `NativeProfile`（订阅/角色/预设）、`NativePlanner`（规划器/资源）、`NativeGrowth`（养成）；`ui/profile/types.ts` 只保留局部 UI 状态别名与空态 fallback |
| `crates/workbench/src/reactive_bridge.rs`、`ui/shell/native-stores.ts` | 唯一响应式发布与共享 store 订阅 seam；planner/growth 不新建第二套 `subscribe` |

### seam 与调用路径

- 所有拥有角色/规划器/养成动作返回或广播的快照仍走 `ProfileChannel` → `reactive_bridge::publish` → `ui/shell/native-stores.ts` 的 `profileStore`；不新增 `NativePlanner.subscribe` / `NativeGrowth.subscribe`。
- Planner 目标/场景/资源/求解动作：`NativePlanner` → `with_bridge`（先 `refresh_data_revision`，动作后 `touch_ui`）→ `ProfileBridge::snapshot`；动作内部 `invalidate_planner_revision` 推进 `RoleDataRevisions.planner`，同时使 `TriageCache` / `EnhanceCache` 的 `build_target_revision` 改变。
- Growth 动作：`NativeGrowth` 读取 `ProfileBridge::current()` 的 DB/资料包/共享缓存；`save/delete` 返回 `ok: true` 时 `revisions.notify(growth_only)`，`counts` 与 `growth_dashboard` 键自动改变，Profile 快照由通知 effect 重发。
- 资料包热更新：`Encyclopedia::revision()` 在 swap/reset 后递增；`refresh_data_revision` 写入 `RoleDataRevisions.data`，所有 data 依赖缓存（及 Triage/Enhance 的 `data_revision`）自动 miss。

## codebase-design 词汇（深模块 / 浅门面 / seam）

- **Deep module**：`RoleSnapshotCache` 隐藏全部缓存所有权、键比较与未命中构建；`ArtifactAnalysis` 隐藏 triage/enhance 计算与有界内存策略。调用方只提供 uid/输入或域动作，不接触内部 entry 队列。
- **Shallow facade 清理**：planner 与 growth 不再作为 `profile_bridge.rs` 内的纯透传壳，而是由各自领域模块直接实现窄 `NativePlanner` / `NativeGrowth` 接口；`profile_bridge.rs` 只保留拥有角色/预设投影门面。
- **Seam**：修订通知统一走 `RoleDataRevisions` seam，数据库读取统一走领域 store（`profile_store` / `artifact` / `growth::store` / `presets` / `inventory`）的 `ReadTx` seam，响应式发布统一走 `reactive_bridge` seam；新增缓存必须先写出其依赖的修订列并补 miss 断言。

## 导航与修改约束

- 修改 profile/planner/growth 缓存逻辑前先读本文件修订表与依赖矩阵；新增缓存键必须显式纳入所依赖修订（目标/数据修订不得省略），并补「同键命中 + 修订 miss」测试。
- 禁止 `data_present` / `data_available` 等 `bool` 数据能力标记；资料包可用性与版本只经 `DataRevision`。
- 禁止向 `profile_bridge.rs` 回堆 planner/growth 方法或 SQL；新领域动作先落独立 bridge 模块的 `#[derive(JsObject)]` 契约，再由 TSX 直接从 `genshin-go/native` 消费（不得恢复 `ui/profile/bridge.ts` 浅层包装）。
- 禁止在测试中依赖已移除的桥接内计数钩子；缓存命中用 `genshin_go_core::test_metrics` 的 SQLite 连接/读取计数或显式缓存键断言，夹具观测只经 `BridgeObservers`（`fixture` feature）注入。
- 架构 guard：`crates/workbench/src/profile/architecture_tests.rs` 守卫单桥接行数/方法数（`profile_bridge.rs` ≤ 1900 行且 `NativeProfile` ≤ 32 方法、`planner/bridge.rs` ≤ 600 行且 `NativePlanner` ≤ 20 方法、`growth/bridge.rs` ≤ 1500 行且 `NativeGrowth` ≤ 8 方法）、禁止回堆 `planner_`/`growth_` 方法、禁止 `bool` 数据标记与桥接 SQL、禁止恢复计数钩子、强制 `ArtifactAnalysis` 修订键。
- 修订矩阵单测：`profile_bridge_tests.rs` 覆盖 growth/planner/presets/data 与 roster/inventory 的键/命中矩阵及 TempDb 跨 interface 测试（预设增改、养成编辑、资料包热更新）；`inventory/analysis.rs` 单测覆盖 Triage/Enhance 对目标与数据修订的失效。
- 静态门禁接线：#346 已通过 `scripts/check-architecture.ps1` C3（由 `scripts/check-static.ps1` 零豁免调用）与 `profile::architecture_tests` 一起检查 `profile_bridge.rs`/`planner/bridge.rs`/`growth/bridge.rs` 行数与方法数、`bool` 数据标记、桥接 SQL/领域表名、`perf_metrics` 钩子、`DataRevision` 与修订键。总索引见 [docs/architecture/README.md](README.md)。
