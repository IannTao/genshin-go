# Worker Spec 模板（防漂移必读）

用于 Genshin-Go 并行开发中的每张 worker 工单/Issue 派发。spec 必须显式写出触发领域对应的权威架构文档与禁止模式；worker 开工前先读文档，完成后在报告中写明删除项与新增护栏。与 `docs/architecture/README.md`、`docs/agents/parallel-development-playbook.md`、`docs/agents/reviewer-checklist.md` 配套。

```markdown
## 任务与范围
- 票号 / 分支 / worktree / 允许修改的目录与文件边界：
- 禁止顺手修改的共享范围（`ui/design/`、`assets/`、`crates/genshin-data-gen`、生成 `.d.ts`、无关页面/桥接）：

## 防漂移必读（按触发领域勾选，并写清本票遵守的 seam）
- [ ] 图标/图片槽位 → `docs/architecture/icon-pipeline.md`（只走 `IconRef` / `ui/iconLoader.ts` / `NativeIcons`；禁止页面 Map/`iconPathCache`/第二份 `ImageCache`/新 `async fn icon`）
- [ ] 响应式桥接/订阅/tone → `docs/architecture/reactive-bridge.md`（只走 `reactive_bridge.rs` / `ui/shell/native-store.ts` / `native-stores.ts` / `ui/design/tone.ts`；禁止手写槽位、`revision.fetch_add`、`let delivered`、直接 `Native*.subscribe`、重复 tone 映射）
- [ ] Profile / planner / growth 缓存或桥接 → `docs/architecture/profile-domain.md`（缓存键显式携带 `RoleDataRevisions` 与 `DataRevision`；禁止 bool 数据版本、桥接 SQL/领域表名、`perf_metrics` 钩子、回堆 `profile_bridge.rs`）
- [ ] `genshin-go/native` 字段/类型 → `docs/architecture/native-bridge-typing.md`（Rust `#[derive(JsObject)]` 单一事实源；禁止 `Value` 契约方法、`ui/**/bridge.ts`、重复 DTO；改字段后 `nsh check` + `./scripts/check-native-types.ps1 -Sync`）
- [ ] 圣遗物快照/属性投影/数据库读路径 → `docs/architecture/artifact-model.md`（只走 `inventory::snapshot` / `ArtifactSnapshotEntry` / `genshin-data::keys`；禁止 `local_db.rs` 领域 SQL、重复 `artifacts_json` 解析与影子模型）
- [ ] 背包页面/筛选/异步状态 → `docs/architecture/inventory-workspace.md`（只走 `QueryState` / 共享 request guard；禁止孤立 `linkedSignal`、手写失效清单、恢复 `InventoryBrowser` 转发壳）
- [ ] 米游社 `daily_note`/`game_record` → `docs/architecture/miyoushe-record-client.md`（共享 `RecordClient` 与实例级缓存；禁止第二份版本/header/`HOST`/`OnceLock`）
- [ ] 测试/夹具/`.windows`/根测试 → `docs/adr/ADR-0005-production-test-isolation.md` + `docs/agents/testing-seams.md`（新测试放 `tests/.fixture/tsx-<page>-*.test.tsx` 或 `.windows/`；不向根 `*.test.tsx` 堆叠；生产不得引用 `fixture::*`/夹具 Base64）
- [ ] trait/`dyn` adapter/重导出文件/共享测试夹具/核心读查询 → `docs/architecture/seams.md` + `docs/agents/seam-review-checklist.md`（默认先做删除测试，删除“以后可能用到”的间接层；禁止纯透传重导出文件、单实现且无测试 fake 的 `dyn` trait、重复 `FakeCatalog`、无 `WHERE` 全表/全 UID 扫描；新增 `dyn` trait 必须补真实第二 adapter 或可替换测试 fake；按 id 查询必须参数化主键/索引 SQL + `EXPLAIN QUERY PLAN`/行数断言；`artifact-engine` 夹具统一来自 `test_support.rs`）

## 禁止模式（本票不得引入）
- 第二份真相源 / 影子缓存 / 页面临时 Map / 手写重复 DTO / 复制 tone 映射；
- 绕过共享 module 或只测私有 helper（必须测公开契约/真实交互或确定性 seam）；
- 只增加新实现不删除被替代的旧实现、旧接口、死测试与重复夹具；
- 假 seam（仅供测试的旁路接口、进程级 OnceLock、bridge 内计数钩子）与无真实替换点的单实现 `dyn` trait；
- 只加新间接层不删旧实现、纯透传重导出文件、重复 `FakeCatalog`、零生产调用/已删除设计原语回潮、无 `WHERE` 的全表/全 UID 核心查询；
- 在 `check-static.ps1`/`check-windows.ps1` 失败时删规则、加 allowlist 或手改生成物“修绿”。

## 测试与验收
- 新增/修改测试位置与意图级覆盖（先红后绿；说明替换/下沉了哪个旧用例）：
- 需要更新的架构文档/索引/ADR/guard：
- 开发期快检：`./scripts/check-static.ps1`；触及 Rust/桥接再跑 `./scripts/check-windows.ps1 -Fast`；UI 视觉变化跑 `./scripts/capture-ui.ps1 -Seeded` 并核对相关页面；脚本/文档跑对应 `-SelfTest`。单票不跑完整 `./scripts/check-windows.ps1`。

## Worker 报告必须包含
1. **改了什么**：commit SHA、改动文件清单、门禁结果（含定向 `.windows`/夹具/自测）。
2. **删除了什么**：被替换的旧实现/旧测试/重复 DTO/死代码/旧文档或旧索引条目（无删除也要明确写“无”并说明原因）。
3. **加了什么护栏**：新增/更新的静态规则（`check-architecture.ps1`/`check-seams.ps1`/`check-dead-code.ps1` 含 `-SelfTest`）、Rust 架构测试、单测或文档指针；不得只留聊天约定。
4. **保留/新增 seam 与删除测试结论**：涉及 trait/`dyn`/重导出/测试夹具/核心查询时，写明删除测试结论、保留理由或第二 adapter/测试 fake；无涉及写“无”。
5. **残余与风险**：未覆盖场景、待协调者处理项、需要同步的 memory/skill 要点。
```

## 长任务与等待

- 任何长测试/全量门禁/截图/构建用 `scripts/run-blocking.ps1` 或足够大的单次 timeout 等到退出码；禁止后台未结束时先结束回合（见 `parallel-development-playbook.md` 第 6 节）。
- 长中文 `--body` / `--question` 写入临时文件用 `--body-file` / `--note-file` / `--text-file` 传递。
