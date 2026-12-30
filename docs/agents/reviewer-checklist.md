# Reviewer Checklist（架构与防漂移审阅）

每次审阅分支/PR 或阶段交付时使用。先跑自动化门禁，再按判断性标准检查；发现新反模式先补规则再要求修票，避免口头约定。权威文档入口：[docs/architecture/README.md](../architecture/README.md)、[docs/architecture/seams.md](../architecture/seams.md) 与 [seam-review-checklist.md](seam-review-checklist.md)。

## 1. 机械检查（必须全部确认）

- [ ] `./scripts/check-static.ps1` 通过（含 `check-architecture.ps1` C1–C8、`check-seams.ps1` C9、`check-dead-code.ps1`、`check-native-types.ps1 -Check`、`nsh check`、UI 规范、文案红线、数据目录隔离、文档链接）。
- [ ] `./scripts/check-seams.ps1` 与 `./scripts/check-dead-code.ps1` 通过，且两者 `-SelfTest` 均在脚本离线自测阶段通过；C9 判断项按 [seam-review-checklist.md](seam-review-checklist.md) 与 [seams.md](../architecture/seams.md) 逐条核对。
- [ ] 触及 Rust/桥接时 `./scripts/check-windows.ps1 -Fast` 通过（Clippy + `cargo test --locked --lib`，覆盖 Rust 架构 guard）。
- [ ] 触及 `genshin-go/native` 契约时已运行 `nsh check` + `./scripts/check-native-types.ps1 -Sync`，且 `types/genshin-go-native.d.ts` 已提交、`-Check` 通过；没有手改 `.nsh/types` 或受控快照。
- [ ] 触及 UI 时按 `docs/agents/testing-seams.md` 检查测试位置：新用例在 `tests/.fixture/tsx-<page>-*.test.tsx` 或 `.windows/`；根 `*.test.tsx`（含拆分后的 Settings/Encyclopedia/Profile/Achievements/Plugins/Wishes）未被重复堆叠；新增/修改的真实窗口测试在 `check-windows.ps1` 隐藏 `.windows` 阶段覆盖范围内。
- [ ] 删除项核对：diff 中被替代的旧实现、旧接口/重导出、死代码、重复夹具、旧测试与手写类型是否同步删除；worker 报告是否写明“删除了什么、加了什么护栏”。
- [ ] 若新增/改变架构边界：`docs/architecture/README.md`、对应 `docs/architecture/*.md`、`docs/agents/testing-seams.md`、`docs/architecture/seams.md`/`docs/agents/seam-review-checklist.md`（涉及 C9 时）与技能指针已同步；静态规则已进 `scripts/check-architecture.ps1`、`scripts/check-seams.ps1` 或 `check-dead-code.ps1` 且有 `-SelfTest`/正反用例。
- [ ] 没有通过删规则、加 allowlist、跳过阶段、绕过生成命令或手改生成资产来“修绿”。
- [ ] 长任务/全量门禁以 `scripts/run-blocking.ps1` 等退出码收尾，汇报包含阶段耗时与实际退出码。

## 2. 判断性标准（重点找回归）

- [ ] **第二份真相源**：是否出现与共享 module 重叠的状态/缓存/映射/DTO/标签表？缓存、tone、图标解析、`RecordClient` 版本头、圣遗物中文标签、桥接类型都应只有一个所有者。
- [ ] **只测了 helper**：新测试是否只调用私有 helper 或复制实现断言，而没有覆盖公开契约/真实用户意图/确定性 seam？关键修复应有先红后绿的回归测试。
- [ ] **假 seam / 测试回渗**：是否新增仅供测试的旁路 API、进程级 `OnceLock`/全局可变状态、桥接内 `perf_metrics` 计数钩子、生产代码 `fixture::*` 或夹具 Base64？测试应使用注入 adapter/loopback/隔离临时目录。
- [ ] **缓存键遗漏 revision**：新增/修改缓存是否声明并包含全部 `RoleDataRevisions` 依赖（尤其是 `planner` 目标修订与 `data` 资料包修订）？是否补了“同键命中 + 各修订 miss”断言？
- [ ] **bool 数据版本能力**：是否用 `data_present`/`data_available` 或 `cache: bool` 代替 `DataRevision`？资料包可用性与版本只能由 `DataRevision::Unavailable`/`Pack(u64)` 表达。
- [ ] **seam 与删除测试（C9）**：是否为修复复制了一份新 adapter/新桥接/generic 壳而不是深化原 module？是否保留了旧实现“以防万一”？先问删除测试（删掉间接层后复杂度是转移给更合适所有者还是消失）；单实现 `dyn` trait、零收益纯透传重导出文件、重复 `FakeCatalog` 必须删除而非堆叠。确有真实变化点时，新 `dyn` trait 必须有真实第二 adapter 或可替换测试 fake，并在 [seams.md](../architecture/seams.md)「保留的 seam」说明理由，否则改具体类型/泛型/函数；`artifact-engine` 测试夹具只能来自 `crates/artifact-engine/src/test_support.rs` 的 `FakeCatalog`/`artifact`/`crit_target`。
- [ ] **核心查询与设计原语**：核心读查询是否仍按 UID 全量加载后在内存过滤？按 id/主键查找必须参数化 SQL（如 `WHERE id = ?2`）并走主键/索引，补 `EXPLAIN QUERY PLAN` 或 `metrics.rows` 行数断言；不得新增无 `WHERE` 的全表/全 UID 扫描。`ui/design/components/*.tsx` 不得新增零生产调用导出原语，且不得恢复已删除的 `BodyText`/`StatusStrip`/`PageToolbar`。
- [ ] **桥接边界**：是否向 `profile_bridge.rs` 回堆 planner/growth 方法、SQL、领域表名或 `serde_json::Value`？是否重新引入浅层 `ui/**/bridge.ts` 或 `types.ts` 重复 DTO？文件/方法数是否逼近阈值（`profile_bridge.rs` 1900/32、`planner/bridge.rs` 600/20、`growth/bridge.rs` 1500/8）？
- [ ] **图标/响应式旁路**：是否出现页面图标 Map/`iconPathCache`/永久缓存 `null`、桥接 `ImageCache::open*`/新 `icon` 端点、手写 `ListenerSlot`/`BridgeSlot`/`revision.fetch_add`/`let delivered`、直接 `Native*.subscribe` 或重复 tone 映射？
- [ ] **数据库与事务**：`local_db.rs` 是否保持通用存储（无领域 SQL/表名/JSON）？`artifacts_json` 是否仍只有 `inventory/snapshot.rs` 一个解析入口？`diff_snapshots` 等跨表读是否仍在单一 `ReadTx` 事务？
- [ ] **米游社协议**：版本、UA、`x-rpc-*` 头、`HOST`、设备指纹缓存是否全部集中在 `record_client.rs` 且实例级？改动是否覆盖全部 `game_record` 端点与共享契约矩阵测试？
- [ ] **UI/文案/视觉**：若触及 `ui/`，是否符合 `DESIGN.md` 与 `nsh-design-guides`（颜色令牌、7 档字号、4px 间距、≤6px 圆角、共享原语、文案零注释性/零实现泄露）且附真实双主题截图证据？纯重构应保持视觉与文案不变。
- [ ] **新反模式已规则化**：若发现任何新类问题，是否在合并前补到 `scripts/check-architecture.ps1`/`scripts/check-seams.ps1`/`scripts/check-dead-code.ps1`/Rust 架构测试或本清单/[seam-review-checklist.md](seam-review-checklist.md)（并同步权威文档），而不是只留在评审评论？

## 3. 输出格式

审阅结论用两级：
- **阻塞缺陷**：列出文件/行号或行为证据、违反的权威文档/规则、需要删除或替换的对象。
- **非阻塞建议**：不违反硬规则与数据契约的润色/后续项，进入统一 polish 池。
