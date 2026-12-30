# 圣遗物快照模型与分层读 seam（C6 / #342）

所有持久化于 `inventory_snapshots.artifacts_json` 的圣遗物都经由同一条快照读 seam 解码为唯一模型，再投影到背包展示、图鉴/配装预设、角色装备详情、属性汇总与整理/强化/规划分析。业务层不再重复解析 `artifacts_json`、反向解析展示用 `serde_json::Value` 或复制中文词条/部位标签。

## 唯一快照模型与读 seam

| 位置 | 责任 |
| --- | --- |
| `crates/core/src/inventory/snapshot.rs` | `ArtifactSnapshotEntry`（稳定 `instance_guid` + 原始 GOOD `archive::Artifact`，保留等级/星级/套装/主属性/副词条/初始词条与待激活词条）、`ArtifactSnapshot`、`decode_artifacts_json`、`entries_from_artifacts`、`latest`、`snapshot_by_id`、`require_snapshot`、`artifact_upgrade_state`、`exact_initial_substat_count` |
| `crates/genshin-data/src/keys.rs` | `SlotKey::label` / `StatKey::label` / `StatKey::summary_label`：中文部位与词条标签唯一来源 |
| `crates/artifact-engine/src/model.rs` | `upgrade_state_for`：初始词条数与可用强化 roll 的唯一权威推导；`Artifact::upgrade_state` 与快照 adapter 共用 |
| `crates/core/src/inventory/store.rs` | 只经由 `snapshot` 读取圣遗物；`snapshot_weapon_count`、`snapshot_artifact_counts`、`snapshot_material`、`snapshot_counts_by_uid` 提供 `ReadTx` 统计 |
| `crates/core/src/artifact.rs` | 将 `ArtifactSnapshotEntry` 转换为 `artifact_engine::Artifact`，不再自行解码 `artifacts_json` |
| `crates/workbench/src/profile/projection.rs` | `artifacts_json` 与 `static_stats_json` 直接消费 `ArtifactSnapshotEntry` 切片，不再从 JSON `Value` 反解属性（C3 从 `profile_bridge.rs` 拆出的纯投影模块，缓存/修订见 [profile-domain.md](profile-domain.md)） |

### 唯一性约束

- `artifacts_json` 的 `serde_json::from_str` 只允许存在于 `snapshot.rs` 的 `decode_artifacts_json`；错误文案 `无法读取已保存的圣遗物快照` 也只允许出现一处。
- 禁止恢复 `ArtifactEntry` / `EquippedArtifact` / `EquippedArtifacts` / `ArtifactSubstat` 等影子投影结构；需要字段时扩展 `ArtifactSnapshotEntry` 及其方法。
- 禁止在 SQL 中用 `json_each(artifacts_json)` / `json_extract(value, '$.rarity')` 另建统计真相源；概览统计调用 `inventory::store` 的 `ReadTx` 函数。
- 禁止在 `artifact-engine`、`core`、`workbench` 或桥接层复制中文词条/部位 match 表；新增 key 时只更新 `genshin-data::keys`。`proxy-protocol::ArtifactSlot::label` 与配装 `Slot::label` 只是委托该来源的轻量包装。
- 已删除零调用方 `equipped_artifacts` / `equipped_weapons` 及 `EquippedArtifacts`；计划器 `SlotCompletion` 直接携带 `rarity` / `level`，不再维护 `PlannerRun.artifact_levels` 影子表。

## 事务边界

- `inventory::store::diff_snapshots` 在**单一只读事务**中读取快照头、基准快照与对比快照，保证元数据与内容来自同一原子视图。
- `inventory::store::equipment_projection` 仍在一个只读事务里读取最新武器与圣遗物快照；圣遗物解码失败保留为 `EquipmentProjection.artifacts` 的领域错误。
- `profile_store::read_uid_overview_metrics` 与 `read_uid_space_summaries` 各自在调用方的单一 `ReadTx` 中完成：库存统计经 `inventory::store`，角色数经 `roster::character_count`，祈愿数经 `wishes::store::count_records`，成就完成数经 `achievements::store::completed_count`。
- 回归测试：`inventory::tests::diff_snapshots_reads_headers_and_both_snapshots_in_one_read_transaction` 断言 `connections = 1`、`read_transactions = 1`；`diff_snapshots_keeps_a_consistent_view_while_writer_appends_snapshots` 在并发写入下验证原子视图。

## 分层依赖

```text
ui/ TSX（只消费桥接 JSON，无 SQL/快照解析）
        │
crates/workbench/src（profile_bridge / inventory/bridge / planner）
        │  仅调用 core 领域 API；static_stats_json 使用类型化快照模型
crates/core/src
  ├─ inventory::snapshot / inventory::store / artifact / roster / wishes::store /
  │  achievements::store / account_store / game_sign_in_store / profile_store /
  │  playtime_store
  │    各自持有本域表 SQL 与 ReadTx 查询（领域 store）
  └─ local_db.rs（只保留连接、读写事务、迁移触发、凭据加解密包装与通用类型）
        ├─ local_db/tx.rs（事务句柄与核心 UID/授权会话校验原语）
        └─ local_db/{migrations,cipher,files}.rs
crates/artifact-engine（纯模型/评分/推导，无数据库）
        └─ genshin-data（键与权威中文标签）
```

- `local_db.rs` 源码禁止出现任何业务表名或 `SELECT` / `INSERT` / `UPDATE` / `DELETE` / `CREATE TABLE` / `ALTER TABLE` / `json_each` / `json_extract` / `serde_json`。
- 领域 SQL 只能留在对应领域 store；新增领域读路径优先暴露 `tx: &ReadTx<'_>` 函数并在该 store 内编写单测。
- 计划器 / 资源规划 / 预设转换只处理 `ArtifactSnapshotEntry`、`artifact_engine::Artifact` 与 `PresetSlotBinding`，不得新增第二份 `artifacts_json` 解析或中文标签映射。

## 防复发与验证

- Rust 守卫：`crates/core/src/architecture_tests.rs`
  - `local_db_source_keeps_only_connection_transaction_and_migration_roles`
  - `artifact_snapshot_has_one_parse_seam_and_no_shadow_models`
  - `artifact_labels_have_one_authoritative_source`
- 领域 `ReadTx` 单测：`inventory::snapshot::tests`、`inventory::store::tests`、`roster::tests`、`wishes::store::tests`、`achievements::store::tests`、`profile_store::tests`。
- 现有圣遗物分析/配装/筛选/规划回归：`cargo test --locked -p genshin-go-core --lib`、`cargo test --locked -p artifact-engine --lib`、`cargo test --locked -p genshin-go-workbench --lib`，以及隔离夹具/`.windows` 与 `./scripts/check-ui-golden.ps1 -Exact`（纯数据层重构不改变界面视觉）。
- **#346 接线**：`scripts/check-architecture.ps1` C6（由 `scripts/check-static.ps1` 零豁免调用）静态检查 `local_db.rs` 领域 SQL/表名/JSON、`artifacts_json` 单一解码、重复中文标签与 `SlotCompletion`/影子表回潮，并与 `architecture_tests` 双重兜底。总索引见 [docs/architecture/README.md](README.md)。

## 设计笔记（codebase-design）

本重构按「single source of truth + deep module」落地：`inventory::snapshot` 是深模块，把持久化 JSON 形状、稳定实例标识、初始词条推导和标签解析收在窄接口后；调用方只拿到 `ArtifactSnapshotEntry` / `ArtifactSnapshot`。`local_db` 退回通用存储深模块，领域 SQL 回到各自 store 的 `ReadTx` 接口。修改圣遗物、属性、快照投影或数据库读模型的 worker spec 必须先阅读本文件并复用该 seam，审阅时检查单一解析入口、标签来源、事务边界与 `local_db` 分层。
