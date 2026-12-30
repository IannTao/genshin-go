# Inventory Workspace 架构（C5 / #341）

`ui/inventory/InventoryPage.tsx` 已收口为薄入口（仅导出 `InventoryPage` 组件名并转交 `InventoryWorkspace`）。背包页的查询、筛选、排序、分页、视图、选中、展开、弹窗与异步请求状态统一由一个 `QueryState` 驱动，不再维护每个字段各自的 UID `linkedSignal` 或手写选中失效清单。

## 模块导航

| 文件 | 职责 |
| --- | --- |
| `ui/inventory/query-state.ts` | 纯 TypeScript：`QueryState`、`QueryAction`、`reduceQueryState`、派生选择器与不变式检查 |
| `ui/inventory/request-guard.ts` | 单一原语 `createRequestGuard()`：token/generation 竞态守卫 |
| `ui/inventory/workspace.ts` | `createInventoryWorkspaceController()` deep module：唯一 UID `linkedSignal`、字段级 `computed` 选择器、3 条异步请求 lane、桥接动作与通知 |
| `ui/inventory/InventoryWorkspace.tsx` | 页面壳、筛选栏/工具栏、主从布局、对话框；内部 `InventoryBrowserView` 仅接收 `{ workspace, columns, filterColumns }` 三个 props |
| `ui/inventory/InventoryPage.tsx` | Shell 与夹具使用的薄入口，不持有状态 |
| `ui/inventory/{itemViews,triageViews,enhanceViews,compareView,dialogs}.tsx` | 原大文件拆出的纯展示子视图与弹窗 |
| `tests/.fixture/tsx-inventory-workspace.test.tsx` | `QueryState` 不变式、失效矩阵与延迟内存 stub adapter 异步竞态测试 |

## QueryState 状态图

```text
                      props.uid() 变化
                             │
                             ▼
                   createInitialQueryState()
                             │  (唯一 linkedSignal 持有)
                             ▼
  ┌──────────────────────────────────────────────────────────────┐
  │ QueryState                                                    │
  │  查询/筛选: tab, query, filters{rarity,slot,set,weaponType,   │
  │             locked,equipped}, order, page                     │
  │  视图:      itemView, artifactView                            │
  │  历史快照:  historyIndex, historyPage, expanded.historyOpen   │
  │  选中:      selectedItemIndex (null = 空检查器)               │
  │  对比:      compareBaseId, compareTargetId                    │
  │  刷新代数:  revision                                          │
  │  整理分析:  triage{filter,page,revision,data}, conclusionData │
  │  强化推荐:  enhance{target,sort,page,excluded,data}           │
  │  导入/同步: importFlow{open,path,message,pending},            │
  │             sync{open,syncing,message}, exporting,            │
  │             exportConfirmOpen, triageResetOpen, expanded      │
  └──────────────────────────────────────────────────────────────┘
          │ dispatch(action)                      │ computed 选择器
          ▼                                       ▼
   reduceQueryState(state, action)      data / diffData / inspectorItem /
          │                             selectedItemValue / emptyPrimary /
          ▼                             headerImportVariant / hasActiveFilters
    下一个不可变 QueryState             （单字段 computed，无关状态变化不重算）
```

## 失效规则（单一入口）

- **UID 变更**：`workspace.ts` 中唯一的 `linkedSignal(() => { props.uid(); return createInitialQueryState(); })` 重置全部字段（包含原先漏掉的 `setPopoverOpen`、`triageResetOpen` 等 UI 状态）。
- **条件查询变更**：`withCriteriaChange()` 统一重置 `page = 0`、`selectedItemIndex = null` 与 `expanded.setPopoverOpen = false`。`query`、`order`、`filter`、`resetFilters`、`tab` 全部走它；新增筛选器只需在 `InventoryFilters` / `INVENTORY_FILTER_KEYS`（及默认值）登记，自动继承分页/选中/展开失效，不再维护依赖数组。
- **选择契约（#327）**：初始无选中，检查器显示「选择任意物品查看详情」；点击物品唯一选中；切换筛选/排序/分页/页签/历史快照/刷新代数/triage 筛选与分页/强化目标·排序·分页·移出列表均清空选中；`itemView`、`historyPage`、弹窗开关与异步回包不清空选中。
- **异步请求状态**：`triageResult` / `conclusionResult` / `enhanceResult` 只写入对应数据 lane，不扰动选中或筛选。触发条件变化时 reducer 负责清空对应旧数据（如切页签清 `triage.data`/`enhance.data`，整理设置保存后递增 `triage.revision` 并在恢复默认时清空 `triage.data`/`conclusionData`）。
- **刷新代数**：导入提交成功与材料同步成功后 `revision + 1`，只清空 `selectedItemIndex` 与对比快照选择，并触发浏览/对比/分析/强化重新拉取。
- **不变式**：`queryState.ts` 的 `queryStateInvariantViolations` / `assertQueryStateInvariants` 校验分页非负、枚举合法、过滤器非空等；测试在每次 reducer 转换后断言。

## 异步竞态守卫

三条请求 lane（triage、conclusion、enhance）共用 `createRequestGuard()` 实现，各自持有独立 generation：

- `begin()` 递增 generation 并返回 ticket；只有 `isCurrent(ticket)` 的最新回包能落入 sink。
- 旧 ticket 的乱序成功/失败回包全部丢弃；`response.uid` 与请求 UID 不一致同样丢弃。
- 效果 cleanup（切换页签/分类/UID、组件卸载）调用 `cancel(ticket)` 或 `dispose()`，旧请求立即失效；lane 并发互不干扰。
- `workspace.ts` 的 `createInventoryRequests(adapter, sink)` 可注入内存 stub adapter，测试覆盖乱序响应、UID 切换、切页签退订与 dispose。

## 导航与编写约束

- 新增背包筛选器：只扩展 `InventoryFilters`、`INVENTORY_FILTER_KEYS`、默认值和工具栏 UI，使用 `actions.setFilter(key, value)`；禁止新增独立 `linkedSignal` 或手写 page/selection 重置。
- 新增背包视图/弹窗状态：加入 `QueryState` 对应切片与 reducer action，通过 `workspace.ts` 的字段 `computed` 暴露给视图；禁止恢复 62-prop 浅转发壳或 `InventoryBrowser`。
- 新增异步数据：在 `request-guard.ts` 上新增 lane，统一处理继续/失败/退订；不要在组件里另写 token + active 双守卫。
- 防复发守卫：`./scripts/check-dead-code.ps1`（已由 `scripts/check-static.ps1` 调用，保留 `-SelfTest`）检查 `PresetsSection` 死代码未回潮、`InventoryPage.tsx` 保持薄入口、`linkedSignal` 仅存在于 `workspace.ts` 且数量为 1、无 `InventoryBrowser` 浅转发壳及文件规模阈值。总索引见 [docs/architecture/README.md](README.md)。
- 行为与视觉契约：`./scripts/check-windows.ps1 -Changed`（或针对性 `nsh test`）、`tests/.fixture/tsx-inventory*.test.tsx`、`.windows/inventory-*.test.tsx`、`./scripts/capture-ui.ps1 -Seeded -Page inventory` 与 `./scripts/check-ui-golden.ps1 -Exact`。
