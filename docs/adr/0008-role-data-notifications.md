# 按域隔离角色数据通知并在备份与分类同步间共用变化集合

此前祈愿、成就、背包与已拥有角色共用 `history_revision`，养成计划单独使用 `growth_revision`。任一域写入都会让所有数据页重绘，而整体备份恢复与 GGScanner 分类同步又各自用不同方式递增这两个信号：备份恢复无条件递增历史版本，只在当前 UID 的养成计划变化时递增成长版本；扫描器只写已拥有角色，却触发祈愿、成就与背包刷新。新增角色数据域时，通知逻辑还会继续散落在备份、扫描器与角色资料页三处。

现引入 `src/role_data.rs` 作为统一通知接缝：

- `RoleDataChanges` 表示本次实际发生变化的域集合（祈愿、成就、背包、养成计划、已拥有角色）；
- `RoleDataRevisions` 持有五个独立 `Signal<u64>`，`notify(changes)` 只推进对应域。

各地写入路径改为按域通知：

- 祈愿、成就、背包、养成计划各自只监听自己的信号；养成页额外监听背包信号以刷新材料来源；
- 已拥有角色只监听 `roster` 信号；
- 整体备份在恢复事务内根据实际应用的祈愿/成就/养成/背包变更累计 `RoleDataChanges`，随恢复结果返回并由备份页统一通知；
- GGScanner 当前只写已拥有角色，因此只通知 `roster`；后续协议扩展类别时复用同一变化集合；
- 删除 UID 历史会清空全部五类数据，因此通知 `RoleDataChanges::all()`。

整体备份格式保持 v2，仍只包含祈愿、成就、养成计划与背包快照；已拥有角色属于扫描派生数据，不纳入备份。

> 2026-12-05 后续修订：外部 GGScanner 已退役，原 `roster` 域已独立为 `src/roster` 并由内置抓包通过强类型接口直接触发 `RoleDataChanges` 的 `roster` 通知。
>
> 2026-12-30 后续修订（C3 / #339）：`RoleDataRevisions` 扩展 `planner`（配装目标/规划修订）、`presets`（圣遗物预设/自动穿戴）与 `data`（资料包 `DataRevision`）域，并建立 `RoleSnapshotCache` / `ArtifactAnalysis` 显式缓存键；修订表与缓存所有权见 [docs/architecture/profile-domain.md](../architecture/profile-domain.md)。
