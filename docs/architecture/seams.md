# Seam 边界与删除测试（C9 / #345）

本文是 Genshin-Go 的 **seam 存在条件、保留/删除决策与防复发门禁** 的权威说明。与 [artifact-model.md](artifact-model.md)、[reactive-bridge.md](reactive-bridge.md)、[profile-domain.md](profile-domain.md)、[icon-pipeline.md](icon-pipeline.md)、[native-bridge-typing.md](native-bridge-typing.md)、[miyoushe-record-client.md](miyoushe-record-client.md) 并列；worker 在新增 trait、重导出文件、测试夹具或数据库读路径前必须先读本文件。

## 设计词汇（codebase-design）

- **Deep module（深模块）**：窄公开接口背后封装大量实现细节（例：`inventory::snapshot`、`ImageCache`/`NativeIcons`、`RecordClient`、`local_db` 的通用事务层）。模块越深，调用方越不需要知道内部表结构、缓存策略或解析格式。
- **Shallow facade（浅门面）**：只把调用转发到另一个模块、不隐藏复杂性也不提供稳定边界（例：3 行 `pub use genshin_go_core::*` 文件、仅有一个实现却被 `dyn` 包装的控制器 trait）。浅门面只增加跳转与 token 成本，默认删除。
- **Seam（接缝）**：可以被替换而不修改调用方的边界。**Seam 存在的唯一条件**：存在真实的第二变化点（平台、协议、可注入实现、可替换测试 adapter），或者为确定性测试提供有实质行为的可替换 adapter。仅仅「以后可能用到」不算 seam。
- **删除测试（Deletion test）**：删除一个间接层后，复杂度是转移到更合适的所有者，还是只是消失？如果只是消失且没有行为回归，就应删除，而不是保留保险。

## C9 审计与处置（基于 `origin/main` `1ae102d`）

| 项目 | 1ae102d 状态 | C9 处置 | 说明 |
| --- | --- | --- | --- |
| 4 个纯透传重导出文件 | 仍存在：`crates/workbench/src/{account_service,game_proxy,local_db,roster}.rs` | 已删除 | 这些文件只有一行 `pub(use) genshin_go_core::...`；调用方改为直接引用 `genshin_go_core::{account_service,game_proxy,local_db,roster}`，`lib.rs` 不再挂载空模块 |
| 3 个单实现 `dyn` trait | 仍存在：`AppUpdateDriver`（`launcher/settings/app_update.rs`）、`LoginItemHost`（`launcher/settings/startup.rs`）、`PluginInjection`（`plugins.rs`） | 已删除 | 三者全仓均只有 1 个实现且无测试 fake：`AppUpdateController` 直接持有 `AppUpdateService`，`LoginItemController` 直接持有 `Option<Rc<dyn DesktopHost>>`，`GameLauncher` 直接持有 `PluginsSession`（`is_ready` / `injectable_dlls` 成为固有方法） |
| 3 份重复 `FakeCatalog` | 仍存在：`artifact-engine/src/{builds,templates,triage}.rs` 各自 `#[cfg(test)]` 定义 | 已合并 | 唯一夹具为 `crates/artifact-engine/src/test_support.rs` 的 `FakeCatalog`（角色 `BTreeMap<CharacterKey, Option<Element>>` + 套装 `BTreeMap<ArtifactSetKey, SetEffects>`）；三处测试共用并覆盖原行为 |
| `convert_optimizer_build` | 仍存在：`crates/workbench/src/presets/draft.rs`，零生产调用 | 已删除 | 生产路径 `planner.rs` 一直调用 `convert_assignments`；测试改为对 `assignments` 直接调用同一函数并保留往返/校验断言 |
| 3 个零使用设计原语 | 仍存在：`ui/design/components/{BodyText,StatusStrip,PageToolbar}.tsx` | 已删除 | 全仓无生产/测试调用方；同时从 barrel `ui/design/components.tsx`、`DESIGN.md` 与相关技能 pointer 中移除，页面继续使用 `ToolbarCard` / `PropertyRow` 等 |
| `read_preset` 全 UID 扫描 | 仍存在：`load_presets(tx, uid, None)` 后在内存 `retain` | 已改为参数化主键查询 | `WHERE id = ?2 AND uid = ?1`（参数 `[uid, preset_id]`），见下节 |
| 已由前波消失的项 | `equipped_*`、影子表/影子模型、旧 `ImageCache` 副本、`PresetsSection` 等已由 C1–C8 删除 | 如实记录，不重复处理 | 不再恢复；仍由对应架构文档与门禁防守 |

> 本票未修改 `scripts/check-static.ps1` / `scripts/check-windows.ps1`（统一接线由 #346 完成：`check-seams.ps1` / `check-dead-code.ps1` 已接入 `check-static.ps1` 静态阶段与脚本离线自测）；未改动 `types/genshin-go-native.d.ts` 生成契约（Rust 桥接签名未变）。

## `read_preset` 查询路径与门禁

`crates/workbench/src/presets/store.rs`：

```sql
-- 之前：load_presets(tx, uid, None) 读取该 UID 全部预设后内存过滤
-- 之后：READ_PRESET_SQL，参数 [uid, preset_id]
SELECT id, uid, character_guid, config_id, character_name, name
FROM artifact_presets
WHERE id = ?2 AND uid = ?1
```

- 命中的是 `artifact_presets(id INTEGER PRIMARY KEY AUTOINCREMENT)`，只读取目标行再按需 `hydrate` 槽位/自动化/结果；`local_db.rs` 仍不包含领域 SQL（C6 分层未破坏）。
- 回归测试 `presets::tests::read_preset_uses_primary_key_lookup_and_reads_only_the_target_rows`：
  - 在 1 个 UID 下创建 201 个预设后，用 `EXPLAIN QUERY PLAN` 断言 `SEARCH artifact_presets USING INTEGER PRIMARY KEY` 且无 `SCAN artifact_presets`；
  - 用 `genshin_go_core::test_metrics` 断言一次 `read_preset` 只返回 `rows = 3`（1 条预设 + 2 条槽位）与 `queries = 4`，防止回退到全 UID 加载。
- 静态护栏 `scripts/check-seams.ps1` 同时检查该 SQL 含 `WHERE id = ?2`、`read_preset` 不调用 `load_presets`，以及查询计划测试仍存在。

## 保留的 seam 与理由

以下 seam 满足「真实变化点或可替换测试 adapter」，因此保留（不是假 seam）：

| Seam | 真实实现 / 替换 | 保留理由 |
| --- | --- | --- |
| `artifact_engine::ArtifactCatalog` | `EntityCatalog` 生产实现 + `test_support::FakeCatalog` 测试夹具 | 模板/目标/整理验证需要轻量目录替身；泛型 `C: ArtifactCatalog` 无 `dyn` |
| `account_service::Passport` | `SdkPassport` + 测试 `ScriptedPassport` | 扫码/轮询/校验多步协议可脱离网络做确定性测试 |
| `local_db::cipher::CredentialCipher` | `DpapiCipher` + `XorTestCipher` / `ToggleFailingCipher` | 平台凭据保护与失败注入需要替换 |
| `core::http::{Transport, StreamTransport}` | 真实 `Client` + `MemoryTransport` / `ScriptedTransport` | 资源下载与可恢复流式传输的网络边界；`StreamTransport` 为公开请求接口而非 `dyn` 单实现 seam |
| `core::game_proxy::GameProxyPort` | 命名管道实现 + `NoopGameProxyPort` + 测试 `TestPort`/`ProfileProxy`/`FakeWearPort` | 游戏内代理是进程外边界，配装/穿戴测试需要注入 |
| `workbench::launcher::{DesktopHost, GameInstaller, MiyoushePort}` | Windows 原生 host + `Noop*` + `fixture::Environment`/测试 host/端口 | 平台能力与远程协议的边界，且均有测试替身 |
| `workbench::wishes::port::WishSyncPort` | `RealWishSync` + `FixtureWishSync` | 真实祈愿抓取与隔离 fixture 两种实现 |
| `workbench::game_install::sophon::Transfer` | `HttpTransfer` + `FixtureTransfer`/`NoNetwork`/测试传输 | 下载器需要离线 fixture 与多类传输场景 |
| `launcher::settings::preferences::DirectoryOpener`、`native_environment::inject::InjectionBackend` | 平台实现 + `FakeOpener` / `MockBackend` | 文件管理器与注入行为需要 mock 测试 |
| `sign_in::scheduler::SignInDriver` | 社区/游戏真实 driver + `VirtualDriver` | 两个业务 driver 加测试虚拟时钟 |
| `reactive_bridge::ReactiveChannel` | 账户/首页/设置/插件/Profile/祈愿通道 + `ProbeChannel` | C2 多桥接共享发布原语，多真实实现 |
| `agent::source::GameSource`、`live::memory::MemoryReader` | 真实进程/内存实现 + `FixtureSource`/多种测试内存 | 进程外只读采样边界，测试需要夹具 |
| 泛型/内部 trait（`CancellationToken`、`Format`、`DeltaKey`、`MaterialOwner`、`artifact_engine::CancellationToken` 等） | 多个类型实现或泛型约束，不以单实现 `dyn` 包装 | 真实算法/格式多态，不增加假 seam |

补充：`azure_core::http::policies::Policy` 是第三方 SDK 的外部 trait，`PassportHeaders` 实现它用于给 SDK 请求附加认证头，并非仓库内部自造 seam，故不在单实现 `dyn` 清理范围内。

## 删除测试与防复发

1. **禁止纯透传重导出文件**：`scripts/check-seams.ps1` 扫描 `crates/`、`apps/` 下 Rust 文件；若文件有效代码只由 `pub(use)` 重导出语句构成即失败。需要导出时在定义模块直接提供，或让调用方引用 `genshin_go_core`。
2. **禁止单实现 `dyn` trait**：`scripts/check-seams.ps1` 统计仓库内定义的 trait 的 `impl ... for` 数量与 `dyn Trait` 使用；若被 `dyn` 使用且实现少于 2 个（含测试 fake）即失败。需要保留时必须提供真实第二 adapter 或测试替身，并在本节列出理由。
3. **核心查询禁用无 `WHERE` 全表/全 UID 扫描**：`scripts/check-seams.ps1` 校验 `read_preset` 主键 SQL 与查询计划/行数测试；Rust 测试以 `EXPLAIN QUERY PLAN` + `test_metrics` 断言。新增按 id 查询必须走主键/索引并补同类门禁。
4. **死代码/未使用导出**：Rust 侧由 workspace lints 与 `cargo clippy --locked --workspace --all-targets -- -D warnings`（含 `dead_code`/`unused`）在 `-Fast`/全量门禁兜底；TS 侧复用/扩展 `scripts/check-dead-code.ps1`，扫描 `ui/design/components/*.tsx` 的零生产调用导出原语与已删除原语回潮。
5. **测试夹具单一来源**：`artifact-engine` 测试统一从 `crate::test_support` 引入 `FakeCatalog`、`artifact`、`crit_target` 等，不再在测试模块内复制夹具；其他 crate 的 `test_support` 同理。
6. **Worker / Reviewer 约束**：见 [docs/agents/seam-review-checklist.md](../agents/seam-review-checklist.md)。worker spec 必须写「优先删除而不是保留『以后可能用到』的间接层」，reviewer 按删除测试逐项检查新 seam。
7. **脚本与自测**：
   - `./scripts/check-seams.ps1 -SelfTest` / `./scripts/check-seams.ps1`（通过输出摘要并退出 0；违规打印清单并非零退出并指向本文）
   - `./scripts/check-dead-code.ps1 -SelfTest` / `./scripts/check-dead-code.ps1`
   - 两者均已由 #346 接入 `scripts/check-static.ps1` 静态阶段（失败信息指向本文与 [seam-review-checklist.md](../agents/seam-review-checklist.md)），并把两者的 `-SelfTest` 纳入 `check-static.ps1 -SelfTest` 与 `check-windows.ps1` 脚本离线自测阶段。

## 设计笔记（codebase-design）

本次清理遵循「deep module + single source of truth + 删除而非堆叠」：不让 shallow facade 冒充模块边界，也不为不存在的第二 adapter 建 `dyn` 转发。真正需要替换的边界（平台 host、网络传输、协议 SDK、测试夹具）继续保留，并用可执行的 seam 守卫（`check-seams.ps1`、`check-dead-code.ps1`、Rust 查询计划测试）把口头约定变成确定性门禁。新增/修改 seam、重导出、测试夹具或核心读查询的 worker 必须先读本文与 [seam-review-checklist.md](../agents/seam-review-checklist.md)。
