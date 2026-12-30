# Worker / Reviewer Seam 检查清单（C9 / #345）

配合 [docs/architecture/seams.md](../architecture/seams.md) 使用；`AGENTS.md` 要求新 seam、重导出文件、测试夹具与核心读查询先读这两份文档。

## Worker spec 必读约束

- 修改 Rust 模块边界、trait、重导出、测试夹具或数据库读路径前，先读 `docs/architecture/seams.md` 与相关领域架构文档（`artifact-model.md` / `reactive-bridge.md` / `profile-domain.md` / `icon-pipeline.md` / `native-bridge-typing.md` / `miyoushe-record-client.md`）。
- **默认删除而不是保留**「以后可能用到」的间接层：先做删除测试（移除后复杂度是转移到更合适的所有者还是消失？），没有真实第二 adapter 或测试 fake 的 `dyn` trait 直接改具体类型/泛型/函数。
- 禁止新增纯透传重导出文件（`pub(use)` 只有一行的薄壳文件）；需要共享类型时由定义模块导出，调用方直接引用源 crate/模块。
- 禁止新增仅 1 个实现且无测试 fake 的 `dyn` trait；若确有真实变化点，补齐第二 adapter 或可替换测试 adapter，并在 `docs/architecture/seams.md`「保留的 seam」表说明理由。
- 禁止复制测试夹具：`artifact-engine` 测试统一用 `crates/artifact-engine/src/test_support.rs` 的 `FakeCatalog`/`artifact`/`crit_target`；其他 crate 的 `test_support.rs` 同理。
- 核心查询禁止「先按 UID 全量加载再内存过滤」；按 id 查找必须参数化 SQL（如 `WHERE id = ?2`）并走主键/索引，补 `EXPLAIN QUERY PLAN` 或读取行数/大数据集断言。
- worker 报告必须写明：**删除了什么**（文件/符号/行数变化）、**保留/新增了什么 seam 及理由**、**补了哪些护栏/测试**，以及运行过的门禁结果。

## Reviewer 机械 + 判断清单

机械检查（先跑）：

- [ ] `./scripts/check-seams.ps1` 通过（无纯透传重导出、无单实现 `dyn` trait、`read_preset` 主键 SQL/查询计划测试仍在）。
- [ ] `./scripts/check-dead-code.ps1` 通过（无零生产调用设计原语、无已删除原语回潮、Inventory 规模/单一状态守卫通过）。
- [ ] `cargo clippy --locked --workspace --all-targets -- -D warnings` 无 `dead_code`/`unused` 警告；受影响测试通过。
- [ ] 数据库读路径有查询计划/读取行数测试，`local_db.rs` 未新增领域 SQL。

判断检查（逐项）：

- [ ] 新 trait / `dyn` / adapter 是否满足 seam 存在条件（真实第二变化点或可替换测试 adapter）？能否通过删除测试直接删掉？
- [ ] 是否新增了只有转发的重导出文件、浅层 `bridge.ts`、重复 DTO 或重复 `FakeCatalog`？
- [ ] 是否把测试夹具/测试专用钩子渗入生产路径（ADR-0005）？
- [ ] 是否只测了私有 helper 而没有覆盖外部可观察行为/查询计划？
- [ ] 是否出现第二份真相源、页面级缓存或影子模型？
- [ ] 是否在 `docs/architecture/seams.md` 或对应架构文档记录了保留/删除决策？新反模式是否已转成脚本/架构测试而非只写在聊天里？

发现新反模式时：先补规则/守卫（脚本 `-SelfTest` 或架构测试）再修票，避免口头约定。
