# 原生桥接强类型契约与生成类型（C4 / #340）

原生 `genshin-go/native` 模块的请求/响应契约以 **Rust `#[derive(JsObject)]` 为单一事实源**。NSH 从 Rust 源码生成唯一的 TypeScript 声明 `.nsh/types/genshin-go/native.d.ts`，TSX 只消费该生成声明，不再维护手写的重复 DTO 或纯 `as` 强转的浅层 `bridge.ts` 包装。

## 唯一事实源与生成链

| 层 | 位置 | 规则 |
| --- | --- | --- |
| Rust 契约 | `crates/workbench/src/**/bridge.rs` 的 `#[derive(JsObject)]` 结构体与 `#[module]` 方法 | 字段名、可选性（`Option<T>`）、嵌套类型就是所有客户端契约；动作请求也使用 typed request 结构体 |
| NSH 生成物 | `.nsh/types/genshin-go/native.d.ts`（每次 `nsh` 命令刷新，目录被 git 忽略） | `nsh check` 先构建 Rust describe 二进制，再刷新该声明并用其做 `tsc` 类型检查 |
| 受控快照 | `types/genshin-go-native.d.ts`（git 跟踪） | `./scripts/check-native-types.ps1 -Sync` 从 `.nsh/types` 同步；`-Check` 对过期快照直接失败；`tsc` 通过根 `tsconfig.json` 继承 `.nsh/tsconfig.json` 直接读取 `.nsh/types`，快照用于评审与漂移 guard |
| TSX 使用方 | `ui/**` 直接从 `"genshin-go/native"` 导入 `Native*` 模块与生成类型 | 不新增 `ui/*/bridge.ts` 浅层包装；`types.ts` 只保留纯 UI 局部状态/联合别名，不重复定义 Rust 契约接口 |

### 生成与校验命令

NSH 0.10.1 没有单独的 `nsh types` 子命令；**任何 `nsh` 命令都会把 `.nsh/types` 刷新到当前 `nsh` 版本**，生成入口是：

```powershell
# 1) 刷新 Rust describe + .nsh/types/genshin-go/native.d.ts，并执行 cargo check + tsc
nsh check

# 2) 把生成声明同步到仓库跟踪快照（提交前执行）
./scripts/check-native-types.ps1 -Sync

# 3) 校验跟踪快照未过期（已接入 check-static / CI）
./scripts/check-native-types.ps1 -Check
# 或一步完成：先 nsh check 再比较
./scripts/check-native-types.ps1 -Check -RunNsh
```

Rust 字段改名、增删或类型变化后，`nsh check` 会重新生成 `.nsh/types` 并立即用 `tsc` 检查 TSX；使用旧字段的页面或测试会编译失败。提交前 `-Sync` 更新跟踪快照并使用 `-Check` 防止生成物与 Rust 脱节。`tests/.fixture/nsh.json` 的隔离夹具在 `nsh check` 时同样刷新自身 `.nsh/types`。

## 迁移结果（阶段 1 + 阶段 2）

阶段 1（4 个页面桥接）与阶段 2（C3 后的 profile/planner/growth/icons 桥接）已全部迁为 `#[derive(JsObject)]`，`serde_json::Value` 模块契约白名单为空：

- `crates/workbench/src/achievements/bridge.rs`：`AchievementBrowseRequest/Response`、导入/导出响应与嵌套投影；删除 `ui/achievements/bridge.ts` 与 `ui/achievements/types.ts`（纯契约 DTO 已无残留）。
- `crates/workbench/src/encyclopedia/bridge.rs`：`EncyclopediaBrowseRequest/Response`、状态/更新回执、详情与全部类别投影；删除 `ui/encyclopedia/bridge.ts`，`ui/encyclopedia/types.ts` 只保留路由/视图/图标等局部 UI 状态与 helper。
- `crates/workbench/src/inventory/bridge.rs`：浏览/整理/强化/对比/导入/导出/同步请求与响应、行项目与 diff 投影；删除 `ui/inventory/bridge.ts`，`ui/inventory/types.ts` 只保留视图联合类型与 inspector 局部模型。
- `crates/workbench/src/wishes/bridge.rs`：`WishesSnapshot` 成为 `WishesChannel::Snapshot`，订阅、明细、导入/导出、同步与卡池顺序均为 typed 结构；删除 `ui/wishes/bridge.ts`，`ui/wishes/types.ts` 只保留局部 UI 类型别名。
- `crates/workbench/src/profile_bridge.rs` + `profile/contracts.rs`：`NativeProfile` 订阅回执、全部预设动作请求与 `ProfileSnapshot`/详情/预设/图标投影均强类型；`ProfileChannel::Snapshot = ProfileSnapshot`，`ProfileIconRef` 成为生成的判别联合；删除 `ui/profile/bridge.ts`，`ui/profile/types.ts` 只保留局部 UI 别名与空态 fallback。
- `crates/workbench/src/planner/bridge.rs` + `planner/contracts.rs`：C3 独立 `NativePlanner` 的 18 个动作改为 typed request/response，保留 `RoleDataRevisions.planner`、预设修订与 `ProfileChannel` 共享快照语义；审批目标/资源/长期对照请求全部有类型。
- `crates/workbench/src/growth/bridge.rs` + `growth/contracts.rs` + `growth/projection.rs`：C3 独立 `NativeGrowth` 的 7 个方法改为 `#[derive(JsObject)]` 契约，保留 `GrowthDashboardKey` 修订缓存与 save/delete 成功后 `growth` 修订通知；`GrowthKind` 与嵌套 material/craft/experience 投影均为生成类型。
- `crates/workbench/src/icon_bridge.rs`：`NativeIcons.icon(IconRequest) -> IconResponse`，legacy 请求兼容解析仍在 Rust 内部；`IconRequest` 汇总全部页面 `IconRef` 字段。

`ui/shell/native-stores.ts` 的 wishes 与 profile adapter 直接调用 `NativeWishes` / `NativeProfile` 的 `subscribe/unsubscribe`，继续通过共享 `native-store` 单订阅生命周期（C2）。圣遗物与配装仍经 `inventory::snapshot` 与 `genshin-data::keys` 分层读取（C6/C7）；C3 的 profile 领域拆分、修订矩阵与缓存所有权仍以 [profile-domain.md](profile-domain.md) 与 [ADR-0008](../adr/0008-role-data-notifications.md) 为准，本次类型迁移未改变修订表与缓存键。

## 动态 JSON 字段白名单

原生模块请求/响应契约不得使用 `serde_json::Value`；架构 guard 的白名单为空。桥接内部纯投影函数仍可在桥接边界之后使用 JSON 中间值，但必须在 `profile/contracts.rs`、`planner/contracts.rs`、`growth/contracts.rs` 等边界转换为生成的 `#[derive(JsObject)]` 类型，不得把 `Value` 暴露到 `#[module]` 方法签名。

## 验证与防复发

- **Rust 契约测试**：`crates/workbench/src/lib.rs` 的 `bridge_typing_guard_tests` 扫描 `#[module]` 实现：
  - `native_module_contracts_do_not_return_untyped_value` 禁止任何模块契约方法使用 `Value`（白名单为空），并核对 profile/planner/growth 桥接生产代码不直接使用 `serde_json::Value` 契约；
  - `shallow_bridge_wrappers_and_duplicate_dtos_stay_deleted` 禁止重新引入 `ui/**/bridge.ts` 浅层包装或在 `ui/**/types.ts` 重复定义 Profile/Planner/Growth 等生成契约类型；
  - `generated_native_declaration_snapshot_is_current` 检查受控快照包含全部迁移模块与 `ProfileSnapshot`/`PlannerSnapshot`/`GrowthDashboardResponse`/`ProfileIconRef` 等声明，并在 `.nsh/types` 存在时逐字节比对防止过期。
- **生成物校验脚本**：`./scripts/check-native-types.ps1 -Check`（可加 `-RunNsh`）在快照过期时失败；`scripts/check-static.ps1` 已在 `nsh check` 后运行 `-Check`，并调用 `scripts/check-architecture.ps1` C4 静态扫描 `#[module]` 方法 `Value`、已迁移桥接生产 `serde_json::Value`、浅层 `bridge.ts` 与重复 DTO。总索引见 [docs/architecture/README.md](README.md)。
- **类型漂移测试**：任一 `#[derive(JsObject)]` 字段改名或类型变化后运行 `nsh check`，TypeScript 编译器立即报告 TSX/夹具引用错误；不需要等到真实窗口 GUI 测试。Rust 端单测使用 `nsh_core::element::to_json(&typed)` 校验 JSON 投影，避免在测试里绕回手写 `Value`。
- **行为与视觉回归**：受影响页面/夹具（profile/planner/growth、`tsx-inventory*`、`tsx-encyclopedia*`、`tsx-achievements*`、`tsx-wishes*` 与根 `*.test.tsx` / `.windows`）继续覆盖交互；`./scripts/capture-ui.ps1 -Seeded -Page all` + `check-ui-golden.ps1 -Exact` 保持 0 像素差异。
- **AI agent 约束**：修改桥接字段必须同步类型生成并过 `nsh check` / `tsc`；禁止在 `bridge.ts` 中用 `as` 强转绕过类型检查；审阅清单禁止新增 `Value` 桥接与手写重复 DTO。`.agents/skills/nsh/SKILL.md` 与本文件、`AGENTS.md` 保持同一规则指针；profile/planner/growth 领域仍须先读 `docs/architecture/profile-domain.md`。
