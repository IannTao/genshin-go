# 架构评审会话记录（2026-11-28）

2026-11-28 围绕启动器、插件与数据子系统开展架构加深评审的会话记录；方案对比与建议见文末。

- 来源：`antigravity-cli://4c1b8c01-3063-4462-988b-b65054f8afe3`

## 1. User

/improve-codebase-architecture

## 2. Assistant

正在扫描代码库并汇总架构加深候选，等待探索子代理返回详细分析结果。

## 3. Assistant

已收到启动与插件子系统的探索结果，等待数据与领域子系统探索子代理返回。

## 4. Assistant

已生成可视化架构评审报告并尝试在默认浏览器中打开（工作区无任何文件改动）：

- 报告路径：[architecture-review-20261128-163500.html](file:///C:/Users/tyc/AppData/Local/Temp/architecture-review-20261128-163500.html)（`C:\Users\tyc\AppData\Local\Temp\architecture-review-20261128-163500.html`）

本次梳理的 7 项模块深化候选：

1. **收拢游戏启动编排模块，解除首页与扫描器倒置** — `Strong`
2. **深化游戏角色本机库，收窄 `LauncherEnvironment` 接缝** — `Strong`
3. **合并游戏插件存储与 `config.ini` 引擎，消除升级漂移** — `Strong`
4. **按域隔离角色数据通知，统一整体备份与分类同步接缝** — `Worth exploring`
5. **下沉米游社通信模块，消除三套重复 HTTP 与风控逻辑** — `Worth exploring`
6. **统一提权握手模块，消除插件注入 Rust/C# 双语实现** — `Worth exploring`
7. **为官方游戏下载器补齐传输接缝并移除嵌套运行时** — `Speculative`

**首推切入点**：先做第 2 项（深化游戏角色本机库，收窄 `LauncherEnvironment` 接缝），它是近期改动最频繁的枢纽接缝，理顺后可同时消除夹具双轨偏差与跨表 SQL 泄漏，并降低第 1、3、4 项的深化成本。

你希望先深入探讨其中哪一项？

## 5. User

2

## 6. Assistant

我们进入第 2 项（**深化游戏角色本机库，收窄 `LauncherEnvironment` 接缝**）的决策树梳理。以下先确认第一轮的 5 个前置决策（每题直接回复「是」即采纳推荐方案，也可按编号选其他选项或补充约束）：

❓ **Q1** - **测试夹具持久化策略：是否让 `tests/.fixture` 统一使用隔离临时目录的真实 SQLite，彻底删除双轨内存 `Profile`？**

当前 `tests/.fixture/lib.rs` 既手写了 100+ 行内存 `Profile` 假实现，又在 5 个方法里用 `if let Some(scanner)` 切回真实 SQLite（且已漏掉 `check_authorization`，导致真实分叉缺陷）；而 `tests/.fixture/App.test.tsx` 中有 1 个用例依赖「模拟下次授权写入失败」的故障注入。

- **选项 A**：生产与夹具统一运行在隔离临时目录的真实 SQLite 本机库上，移除 `LauncherEnvironment` 上的账号/UID 持久化方法与双轨内存 `Profile`；「并发另一启动器保存」直接测真实 SQLite `revision` 校验，「下次授权写入失败」通过本机库的极窄测试故障注入或库接口单测承接。
- **选项 B**：保留 `tests/.fixture` 的内存 `Profile` 适配器，仅重构消除 `if let Some(scanner)` 分叉（代价是持续维护两套持久化状态机）。

➡️ 是，采纳 **选项 A**：测试与生产共用真实隔离 SQLite（`local-substitutable`），从根源消灭双轨漂移。

---

❓ **Q2** - **外部副作用接缝形态：是否把收窄后的 `LauncherEnvironment` 按能力域拆分为多个窄接缝，而不是保留单个聚合 Trait？**

抽走本机 SQLite 持久化后，剩余约 16–20 个真正有双适配器的外部副作用分布在 4 个互不重合的域：米游社远端与系统时钟、游戏安装与启动、GGScanner 进程、系统目录/文件对话框。当前 `src/launcher/tests.rs` 的 `LayoutEnvironment` 仅测无头布局却被迫实现 17 个空桩方法。

- **选项 A**：按能力域拆分为 3–4 个窄接缝（生产与夹具各自提供适配器），在工作台根部装配并按需传给各页面模块，让每个业务模块只看见自己依赖的接缝，并消除布局测试的大量空桩。
- **选项 B**：保留单个收窄后的 `LauncherEnvironment` 聚合 Trait，为绝大多数方法补上默认实现以减少测试空桩，各模块继续接收统一环境对象。

➡️ 是，采纳 **选项 A**：按能力域拆出窄接缝，提升各业务模块的局部性，并贴合 ADR 0001 中 Windows 能力与跨平台能力的隔离方向。

---

❓ **Q3** - **本次改动范围：是否顺手清除 `LauncherEnvironment` 上单适配器/零覆写的插件方法，同时保持 `settings.json`（默认游戏目录）继续走外部接缝？**

核查源码可知：`plugin_state_path()` 全库 0 处覆写，`fetch_plugin_catalog()` 与 `download_plugin_archive()` 仅有 `NativeEnvironment` 1 个适配器（离线测试靠环境变量 `GENSHIN_GO_PLUGIN_CATALOG` 完成），属于典型的单适配器假想接缝；相反，`load_default` / `save_default` / `discover` / `validate` 在 `tests/.fixture` 中使用虚拟路径（如 `C:/原神`）与「模拟配置写入失败」做了真实双适配器测试，且 ADR 0002 明确要求游戏安装目录保留在 `settings.json`。

- **选项 A**：本次一并移走 `LauncherEnvironment` 上零覆写与单适配器的插件方法（`plugin_state_path` 归回游戏插件模块，仅保留数据根目录派生），`settings.json` 与目录发现/校验继续走外部接缝不变。
- **选项 B**：本次仅处理 SQLite 持久化与账号/UID 相关接缝，插件方法全部留到第 3 项再动。
- **C**：连同 `settings.json` 一并收进本机数据目录模块，并同步改造 `tests/.fixture` 中依赖虚拟游戏路径的测试用例。

➡️ 是，采纳 **选项 A**：顺手消除单适配器假想接缝，不动已有真实双适配器的 `settings.json` 路径，控制改动面。

---

❓ **Q4** - **平台原语隔离（ADR 0001）：是否在本机库内部抽出「凭据保护」内部接缝并收拢 `atomic_write` 与随机 ID 生成，暂不改动 `Cargo.toml` 的跨平台编译条件？**

目前 `account_store.rs` 写死了 Windows DPAPI，7 个本应平台无关的业务模块直接调用 `windows::core::GUID::new()` 生成文件名或随机数，8 个模块反向依赖 `native_environment::atomic_write`（临时文件统一叫 `settings-*.tmp`）；但当前 `Cargo.toml` 的 `rusqlite` 与 CI 仍仅面向 Windows。

- **选项 A**：在本机库内部设立「凭据保护」内部接缝（生产适配器走 Windows DPAPI，测试可用内存/明文测试适配器），并将 `atomic_write` 与随机 ID 工具移入公共本机存储模块以消除 7 处业务模块对 `windows::core::GUID` 的直接依赖；暂不动 `Cargo.toml` 的目标平台依赖分组与 `src/lib.rs` 顶层 `#[cfg(target_os = "windows")]`，待 Android 伴随端真正立项再放开。
- **选项 B**：本次直接将 `rusqlite` 与数据查看模块提升为跨平台编译（不限于 Windows）。
- **选项 C**：暂不抽离 DPAPI 与 `GUID`，完全维持现状（仅整理 SQLite 事务与接缝）。

➡️ 是，采纳 **选项 A**：以最小改动消除业务模块对 Windows 原语的散落耦合，既改善测试隔离，又避免为尚未启动的 Android 端过度提前改造构建配置。

---

❓ **Q5** - **模块命名与领域归属（对齐 `GLOSSARY.md`）：是否将误命名的 `account_store` 重命名为中性的 `local_db`（本机库），在同一深模块内分别承载库基础设施、游戏角色空间与米游社授权凭据？**

`GLOSSARY.md` 严格区分**米哈游账号**、**米游社授权**与**游戏角色**，但物理库 `launcher.sqlite3`（ADR 0002）同时保存按游戏角色（UID）归档的业务表、唯一米游社授权表以及扫描器设置。继续叫 `account_store` 会让 5 个游戏角色模块都反向依赖「账号存储」，而叫 `character_store` 又无法覆盖米游社授权与设备标识。

- **选项 A**：更名为 `local_db`（物理文件保持 `launcher.sqlite3` 不变），单一深模块统一管理建库、迁移、只读/写事务与表内校验，内部清晰划分为「库基础设施」「游戏角色空间与历史清理」「米游社授权凭据」三组职责；不向 `GLOSSARY.md` 添加纯技术术语。
- **选项 B**：拆成多个顶层模块，例如 `local_db`（纯连接/迁移/事务/原子写盘）+ `profile_store`（游戏角色空间）+ `authorization_store`（米游社授权凭据）。

➡️ 是，采纳 **选项 A**：先收敛为单一高内聚深模块 `local_db`（需要时内部子文件拆清即可），避免重新制造多层浅透传。

---

你可以直接回复（例如「全选是」，或「1A 2A 3B 4A 5A」并补充想法），确认后我再推进下一轮更具体的设计决策。

## 7. User

Q1 是 Q2是 Q3 yes Q4 yes Q5 yes

## 8. Assistant

第一轮的 5 个前置方向已锁定（真实隔离 SQLite、按能力域拆窄接缝、顺手清理单适配器插件方法、内部隔离平台原语、重命名为 `local_db`）。基于源码中既有测试和并发约束，以下是第二轮（也是最后一轮）细化决策：

❓ **Q6** - **`local_db` 连接与事务模型：是否采用「构造期单次初始化 + 按操作短连接事务闭包」，而非单长连接 `Mutex<Connection>`？**

核查现有约束：`account_store.rs` 存在多线程/多启动器并发抢写（`concurrent_first_saves`）、旧版 `.dpapi` 文件被占用后下一次打开须自动重试清理（`retries_interrupted_cleanup`），且 `account_service` / `community_service` / `inventory/mihoyo` 在 `spawn_blocking` 后台线程读库。

- **选项 A**：`LocalDb` 在实例构造（或首次访问）时执行一次目录创建、旧 `.dpapi` 清理（若失败则不标记完成，后续调用继续重试）与 Schema 迁移；每次操作通过只读/写事务闭包打开短连接并统一配置 `foreign_keys`、`secure_delete` 与 `busy_timeout`，写事务自动强制 `Immediate` 且统一映射错误，同时在事务对象上直接提供角色空间存在性校验与当前米游社授权校验（消除 `inventory/store.rs` 的跨表原生 SQL 泄漏与 `growth/store.rs` 漏用 `Immediate` 事务的缺陷）。无全局连接互斥锁争用，天然兼容多进程并发。
- **选项 B**：`LocalDb` 内部长期持有一条受 `Mutex<Connection>` 保护的连接，完全省略每次打开连接的开销，但 UI 线程与 `spawn_blocking` 后台读库会串行抢锁。

➡️ 是，采纳 **选项 A**：构造期一次初始化 + 统一事务闭包，兼顾消除重复初始化开销、多进程安全与零跨表 SQL 泄漏。

---

❓ **Q7** - **外部副作用接缝分组：是否将收窄后的外部副作用拆为 2 组核心接缝（跨平台「米游社远端与时钟」+ Windows「桌面与游戏运行」），而非拆为 4 个细碎小接缝？**

移除 6 个持久化方法与 3 个单适配器插件方法后，剩余真正存在生产/测试双适配器的外部副作用恰好沿 ADR 0001 的平台分界自然聚成 2 组：
1. **米游社远端与时钟接缝**（7 项：扫码创建/轮询、UID 验证、授权检查、社区时钟、自动签到提交、米游社材料同步）——未来 Android 伴随端可直接复用；
2. **Windows 桌面运行接缝**（游戏目录发现/默认目录/校验/启动/插件注入、Sophon 下载安装、GGScanner 进程启动、系统文件夹选择与打开）——纯 Windows 桌面能力。

- **选项 A**：拆为以上 2 组窄接缝，并为测试侧提供最小默认桩实现（彻底消除 `LayoutEnvironment` 的 17 个空桩），后续推进第 1 项「启动编排模块」时再顺势理顺启动与扫描器部分。
- **选项 B**：一步细拆为 4 个独立接缝（米游社远端与时钟、游戏目录与安装、启动与扫描器、系统对话框与目录打开），每个页面模块只拿最小子集，但 `tests/.fixture` 与根装配会增加较多胶水样板。

➡️ 是，采纳 **选项 A**：2 组接缝与 ADR 0001 一一对应，杠杆最高且不过度碎片化。

---

❓ **Q8** - **「授权写入失败」用例与 `pub` 接口纯净度：取消内存 `Profile` 后，是否将「下次授权写入失败」的 UI 回退断言迁入 crate 内部测试，保持 `nsh-app-genshin-go` 的 `pub` 接口零测试后门？**

核查确认：`tests/.fixture` 是独立 crate（`genshin-go-fixture`），只能访问 `nsh-app-genshin-go` 的 `pub` 项。取消双轨内存 `Profile` 后，`tests/.fixture/App.test.tsx` 中「另一启动器先保存授权」可直接对同一隔离 `LocalDb` 触发真实 SQLite `revision` 冲突；但 `App.test.tsx:538` 的「模拟下次授权写入失败」需要在续期写库时临时注入一次失败。

- **选项 A**：不向生产 `pub` 接口暴露测试专用故障开关；`tests/.fixture` 全部跑在真实隔离 SQLite 上（覆盖真实并发冲突与授权检查，同时顺手修掉夹具 `check_authorization` 漏转发缺陷），把「写库失败后界面保留原账号并可重试成功」的故障注入测试迁入 crate 内部（在 `#[cfg(test)]` 下复用 SQLite 触发器或内部测试钩子验证，遵循「替换而非叠加」测试原则）。
- **选项 B**：在 `LocalDb` 上公开一个显式的故障注入接口给 `tests/.fixture` 调用，使 `tests/.fixture/App.test.tsx:538` 原地保留不迁移。

➡️ 是，采纳 **选项 A**：保持公开接缝干净，同时覆盖率不降反升（夹具直测真实 SQLite 持久化与并发冲突）。

---

❓ **Q9** - **Schema 注册与迁移测试清理：是否统一由各业务模块自持 DDL 常量，并用前向版本建库替代迁移测试里硬编码的 10 表 `DROP TABLE`？**

目前 `ACHIEVEMENT_SCHEMA` 硬编码在 `account_store.rs`、`COVERAGE_SCHEMA` 孤立在 `inventory.rs`，其余表 DDL 在各域 `store.rs`；同时 `account_store.rs` 的 v4/v6 迁移测试靠先建 v13 再硬编码 `DROP TABLE` 10 张表倒退版本，每加新表都会破坏旧测试。

- **选项 A**：各业务域统一自持其建表/升级 DDL 常量，由 `local_db` 迁移表按版本顺序注册；v4/v6/v12 迁移测试改为按目标版本前向建库，删除脆弱的 `DROP TABLE` 清单，并保留迁移全部 `#[ignore]` 实机验证测试。
- **选项 B**：只把 `ACHIEVEMENT_SCHEMA` 迁回 `achievements`，迁移测试保持原样不动。

➡️ 是，采纳 **选项 A**。

---

❓ **Q10** - **接口设计探索方式：所有约束落定后，是否先运行一轮「Design It Twice」（并行 3 个子代理分别设计截然不同的 `local_db` + 2 组外部接缝方案并对比），再定稿实施？**

- **选项 A**：先做「Design It Twice」，从「极简入口」「高灵活性」「高频调用方最省心」三个维度并行出 3 套具体 Rust 接口方案，横向对比深度、局部性与接缝位置后再敲定最终接口并进入实现。
- **选项 B**：约束已经足够明确，跳过多方案对比，直接出最终重构计划并开始改代码。

➡️ 是，采纳 **选项 A**：`local_db` 与外部接缝是全库枢纽接口，动手改几十处调用点前对比 3 套设计投入产出比很高。

---

同样直接回复确认（如「全选是」或逐题指定）即可；若 Q10 选 A，我将立即先展示问题空间草图并并行启动 3 个设计子代理。

## 9. User

Q6YES Q7 YES Q8 YES Q9 YES Q10 YES

## 10. Assistant

已按确认的 Q1–Q10 约束并行启动 3 个设计子代理，分别从**极简入口**、**高频调用方最省心**、**面向扩展的端口与适配器**三个方向设计截然不同的接口方案。在它们生成期间，先为你勾勒本次重构的**问题空间**，便于稍后横向对比：

---

### 一、新接口必须满足的约束

1. **持久化统一收口到 `local_db`**
   - 物理库保持 `launcher.sqlite3`（ADR 0002），覆盖所有按**游戏角色**（UID）归档的业务表、唯一**米游社授权**表、设备标识与扫描器设置。
   - 构造或首次访问时完成一次目录创建、旧版 `.dpapi` 清理（若某次清理失败则保持未完成并在下次重试）与 v1→v13 迁移；各业务模块自持 DDL 常量，统一注册到 `local_db` 迁移表。
   - 每次读写采用短连接事务闭包，统一启用 `foreign_keys`、`secure_delete`、`busy_timeout`，写事务强制 `Immediate` 并统一映射错误；事务对象直接暴露角色空间存在性与当前米游社授权校验，消除业务模块跨表写原生 SQL。
   - 句柄需同时支持 UI 主线程共享与 `tokio::task::spawn_blocking` 跨线程传递。
   - 统一承载原子写盘（去除硬编码 `settings-*.tmp` 前缀）与平台无关随机 ID 生成，消除业务模块对 `windows::core::GUID` 的 7 处直接依赖。
2. **外部副作用拆为 2 组窄接缝，移除假想接缝**
   - **米游社远端与时钟接缝**（7 项，对齐 ADR 0001 跨平台方向）：扫码创建/轮询、UID 归属验证、授权检查、社区时钟、**自动签到**、**背包仓库**材料同步。
   - **Windows 桌面运行接缝**（纯 Windows 能力）：游戏目录发现/默认目录读写（`settings.json`）/校验、普通启动与**插件注入**启动、官方游戏下载安装、GGScanner 进程启动、系统文件夹选择与打开。
   - 从外部接缝移除零覆写的 `plugin_state_path` 与单适配器透传的 `fetch_plugin_catalog` / `download_plugin_archive`。
3. **双 crate 可见性与测试隔离约束**
   - `tests/.fixture` 是独立 crate（不直接依赖 `rusqlite`），只能通过 `nsh-app-genshin-go` 的 `pub` 接口驱动工作台；`pub` 接口不得包含测试专用故障注入后门。
   - 生产与 `tests/.fixture` 统一运行在隔离临时目录的真实 SQLite 上，彻底删掉夹具的双轨内存 `Profile` 假实现与 `if let Some(scanner)` 分叉；`LayoutEnvironment` 只需极少量声明即可挂载无头布局测试。
   - 保持 `Cargo.toml` 目标平台依赖分组与 `src/lib.rs` 顶层 `#[cfg(target_os = "windows")]` 暂不变动，满足 `unsafe_code = "deny"`、`unwrap_used = "deny"`、`missing_docs` 与 `unreachable_pub` 门禁。

---

### 二、依赖分类（决定测试跨接缝的方式）

| 依赖 | 分类 | 测试适配器策略 |
| --- | --- | --- |
| 本机 SQLite 数据库与导出/备份原子写盘 | `local-substitutable` | 生产与 `tests/.fixture` 共用隔离临时目录真实 SQLite，不另造内存假库 |
| 凭据加密存储（Windows DPAPI） | `local-substitutable`（内部接缝） | 生产适配器用 DPAPI，crate 内单测可注入可逆测试适配器，另留专项 DPAPI 往返测试 |
| 米游社远端（扫码、UID 校验、自动签到、材料同步）与系统时钟 | `mock` | 经「米游社远端与时钟接缝」在测试中注入模拟适配器 |
| Windows 注册表/进程启动/插件注入/GGScanner/安装器/系统对话框 | `ports & adapters` | 经「Windows 桌面运行接缝」在 `tests/.fixture` 与布局测试中注入受控适配器 |

---

### 三、约束落地草图（仅用于具象化问题边界，非最终方案）

```rust
// 问题核心：所有业务模块不再拿 Result<PathBuf, String> 自己 open()，
// 也不再把 31 方法的上帝环境传遍全库；
// 而是拿到：本机库句柄 + 仅自己需要的 1 组外部接缝。

// 1) 业务写入（例如背包仓库保存同步材料）直接在统一写事务内完成：
local_db.write(|tx| {
    if !tx.is_current_authorization(&account)? {
        return Err("米游社授权已变化或移除".into());
    }
    // 同一 Immediate 事务内查历史、做备份、写入快照
    Ok(...)
})?;

// 2) 工作台根装配：本机数据目录（衍生 LocalDb + Plugins） + 2 组外部接缝
//    - accounts / community_sign_in / inventory(同步) -> 仅看米游社远端与时钟接缝
//    - home / game_install / scanner / plugins(开目录) -> 仅看 Windows 桌面运行接缝
//    - LayoutEnvironment -> 传默认空外部适配器 + 可选临时目录，零 17 项空桩
```

等待 3 个设计子代理返回完整方案后，我将逐一展示并做深度对比。

## 11. Assistant

已收到「高频调用方最省心」方向的设计方案，等待其余两位设计子代理（极简入口、面向扩展的端口与适配器）返回后统一呈现并横向对比。

## 12. Assistant

已收到第二份设计方案（面向扩展的端口与适配器），等待最后一位「极简入口」设计子代理返回后统一呈现并深度对比。

## 13. Assistant

三个并行设计方案已全部收敛，下面先按顺序逐一呈现，再从**深度**、**局部性**与**接缝位置**做横向对比，最后给出我的明确建议。

---

## 方案 A：极简入口设计（每模块 1–3 入口）

目标：把每个模块与接缝压到 1–3 个高**杠杆**入口，尽可能用类型消除非法状态与协议细节泄漏。

### 核心接口

```rust
// 1) pub mod local_db：3 个 pub 行为入口 + 1 个路径读取 + 2 个 crate 内部事务入口
pub enum ProfileOp<'a> {
    Load,
    SelectUid { uid: &'a str, create: bool },
    DeleteUidHistory { uid: &'a str },
    SaveAuthorization { authorization: Authorization, uid: &'a str, expected: Option<&'a VerifiedAccount> },
    RemoveAuthorization { account: &'a VerifiedAccount },
}
pub enum GrantScope<'a> { DeviceOnly, WebAccount(&'a str), Community(&'a VerifiedAccount) }

impl LocalDb {
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self, String>;
    pub fn profile(&self, op: ProfileOp<'_>) -> Result<Profile, String>;
    pub fn grant(&self, scope: GrantScope<'_>) -> Result<DeviceGrant, String>;
    pub fn data_dir(&self) -> &Path;

    pub(crate) fn read<T>(&self, f: impl FnOnce(&ReadTx<'_>) -> Result<T, DbError>) -> Result<T, String>;
    pub(crate) fn write<T>(&self, f: impl FnOnce(&mut WriteTx<'_>) -> Result<T, DbError>) -> Result<T, String>;
}
// DbError 实现 From<rusqlite::Error> / From<String> / From<&str>；
// ReadTx: Deref<Target = Connection>，WriteTx: Deref<Target = ReadTx>

// 2) 跨平台米游社接缝（3 入口 + 可选 3 入口社区子接缝）
pub struct QrChallenge { pub url: String, /* 内封 poll 与 verify_uid 闭包，隐藏 ticket/device */ }
pub trait MihoyoRemote {
    fn start_qr(&self) -> AccountOperation<QrChallenge>;
    fn check_authorization(&self, account_id: String) -> AccountOperation<bool>;
    fn community(&self) -> Option<&dyn CommunityRemote> { None } // clock / sign_in / sync_materials
}

// 3) Windows 桌面与游戏运行接缝（3 入口委托 3 个小子接缝）
pub enum DirectoryPurpose { GameInstallation, InstallParent }
pub enum GameLaunch {
    Ready(Result<Option<GameProcess>, String>),
    Pending(Pin<Box<dyn Future<Output = Result<Option<GameProcess>, String>>>>),
}
pub trait DesktopHost {
    fn directories(&self) -> &dyn DirectoryHost;          // inspect / validate(path, persist) / pick(DirectoryPurpose)
    fn runtime(&self) -> Option<&dyn RuntimeHost> { None } // launch_game(dir, plugins) / open_directory / start_scanner
    fn installer(&self) -> Option<&dyn GameInstaller> { None } // pending / install（消灭 supports_install 布尔位）
}

// 4) 根装配
pub struct LauncherHost { pub db: Result<LocalDb, String>, pub mihoyo: Option<Rc<dyn MihoyoRemote>>, pub desktop: Rc<dyn DesktopHost> }
```

### 隐藏的实现与取舍
- **高杠杆点**：`GrantScope` 把「只取设备号 / 只取网页 Cookie / 取完整社区凭据」收成单次短连接，直接消除原 `check_authorization` 双次开库与 `inventory` 多解 `community_cookie`；`DbError` 让 6 个业务 store 直接用 `?` 透传错误，消除约 90 处 `database_error`；`Option<&dyn CommunityRemote>`、`Option<&dyn RuntimeHost>`、`Option<&dyn GameInstaller>` 与 `GameLaunch` 消灭布尔能力位和 3 份重复启动方法；`QrChallenge` 在类型上强制先建码再轮询。
- **薄弱点**：`LocalDb::grant` 被设为 `pub`（把明文凭据解密口暴露给 crate 外部）；`ReadTx: Deref<Target = Connection>` 未在编译期阻止误写 SQL；`DesktopHost` 下挂 3 个子 trait 使完整适配器需要多段 `impl` 与 `Some(self)` 转发；`QrChallenge` 每次扫码装箱 2 个闭包。

---

## 方案 B：高频调用方最省心设计

目标：让 8 个业务模块、[src/launcher.rs](file:///C:/Users/tyc/code/Genshin-Go/src/launcher.rs)、[tests/.fixture/lib.rs](file:///C:/Users/tyc/code/Genshin-Go/tests/.fixture/lib.rs) 与 [src/launcher/tests.rs](file:///C:/Users/tyc/code/Genshin-Go/src/launcher/tests.rs) 的默认路径几乎零样板代码。

### 核心接口

```rust
// 1) pub mod local_db：平铺直观方法 + 延迟可重试初始化 + 编译期只读隔离事务句柄
impl LocalDb {
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self, String>;
    pub fn open_default() -> Result<Self, String>;
    pub(crate) fn open_deferred(data_dir: PathBuf) -> Self; // AtomicBool + Mutex：初始化失败可自动重试，成功后无锁快路径
    pub fn data_dir(&self) -> &Path;
    pub fn plugins_root(&self) -> PathBuf;
    pub fn plugin_state_path(&self) -> PathBuf;

    pub fn load_profile(&self) -> Result<Profile, String>;
    pub fn select_uid(&self, uid: &str, create: bool) -> Result<Profile, String>;
    pub fn delete_uid_history(&self, uid: &str) -> Result<Profile, String>;
    pub fn save_authorization(&self, auth: Authorization, uid: &str, expected: Option<&VerifiedAccount>) -> Result<Profile, String>;
    pub fn remove_authorization(&self, account: &VerifiedAccount) -> Result<Profile, String>;
    pub fn load_authorization(&self, account_id: &str) -> Result<Authorization, String>;

    pub(crate) fn read<T>(&self, f: impl FnOnce(&DbTx<'_>) -> Result<T, String>) -> Result<T, String>;
    pub(crate) fn write<T>(&self, f: impl FnOnce(&WriteTx<'_>) -> Result<T, String>) -> Result<T, String>;
    pub(crate) async fn run_blocking<T: Send + 'static>(&self, ...) -> Result<T, String>;
}
// DbTx 不暴露 Connection，提供 query_one / query_opt / query_vec / query_collect + uid_exists / is_current_authorization / snapshot；
// WriteTx: Deref<Target = DbTx>，追加 ensure_uid_space / ensure_active_uid / execute / prepare(PreparedWrite)；
// #[cfg(test)] 提供 TempDb::with_uids(&[...])（Deref<Target = LocalDb>）。

// 2) 两条平铺接缝 + 内置空适配器
pub trait CommunityRemote { /* 7 个方法，全带安全离线默认实现 */ }
pub struct OfflineCommunity;

pub trait DesktopHost { /* 14 个方法：读默认空，写默认 fail-closed 报错 */ }
pub struct NoopDesktop;

// 3) 流式装配
let host = LauncherHost::new(db).with_community(community).with_desktop(desktop);
// 另有 LauncherHost::headless() / native() / native_in(dir)
```

### 隐藏的实现与取舍
- **高杠杆点**：`open_deferred` 用 `AtomicBool + Mutex` 同时保住了「初始化只跑一次的无锁快路径」和「旧版 `.dpapi` 瞬时被占用时无需重启、下次操作自动重试」的既有语义；`DbTx`/`WriteTx` 做到真正的编译期读写隔离；`TempDb::with_uids` 与流式 `LauncherHost` 让布局测试（[src/launcher/tests.rs](file:///C:/Users/tyc/code/Genshin-Go/src/launcher/tests.rs)）缩减到约 14 行。
- **薄弱点**：`LocalDb` 公开与内部合计近 18 个方法，且同样暴露了 `pub fn load_authorization`；`CommunityRemote` 的生产适配器依然持有 `LocalDb`，远端与存储未彻底分离；`DesktopHost` 原封不动保留了 14 个平铺方法（`supports_install` 与 `install_game`、`launch` 家族与目录选择器均未收拢）。

---

## 方案 C：面向扩展的端口与适配器设计

目标：围绕跨平台与未来演进（ADR-0001 Android 伴随端、ADR-0003 GGScanner 四类别同步、候选方案 1 启动编排器）摆放**接缝**，确保后续演进无需重开已有接口。

### 核心接口

```rust
// 1) pub mod storage（跨平台、零 OS 依赖）：统一目录派生、系列备份原子写与随机标识
pub struct AppDataDir { root: PathBuf } // database_path / settings_path / install_journal_path / plugins_root / plugin_state_path
pub(crate) enum ArchiveBucket { WishBackups, WishExports, AchievementBackups, AchievementExports, InventoryBackups, UidBackups }
// 提供 atomic_write / write_bucket_archive / write_bucket_series（统一背包多文件备份）/ unique_uuid / random_u32

// 2) #[cfg(target_os = "windows")] pub mod local_db：零 pub 凭据解密口！
impl LocalDb {
    pub fn open(app_data: AppDataDir) -> Result<Self, String>;
    pub fn app_data(&self) -> &AppDataDir;
    pub fn load_profile(&self) -> Result<Profile, String>;
    pub fn select_uid(&self, uid: &str, create: bool) -> Result<Profile, String>;
    pub fn delete_uid_history(&self, uid: &str) -> Result<Profile, String>;
    pub fn save_authorization(&self, auth: Authorization, uid: &str, expected: Option<&VerifiedAccount>) -> Result<Profile, String>;
    pub fn remove_authorization(&self, account: &VerifiedAccount) -> Result<Profile, String>;
    // device_id / load_authorization / load_community_grant / read(&ReadTx) / write(&mut WriteTx) 全部仅 pub(crate)！
    // ReadTx 既在编译期禁止写，也在运行时以 SQLITE_OPEN_READ_ONLY + query_only=ON 打开
}

// 3) 接缝 A：纯远端、零 LocalDb 耦合的 MiyoushePort（调用方先从 LocalDb 取值传入）
pub trait MiyoushePort {
    fn create_qr(&self, device_id: String) -> AccountOperation<QrSession>;
    fn poll_qr(&self, qr: QrSession) -> AccountOperation<QrStatus>;
    fn verify_uid(&self, auth: Authorization, device_id: String) -> AccountOperation<String>;
    fn check_authorization(&self, auth: Authorization, device_id: String) -> AccountOperation<bool>;
    fn community_clock(&self) -> Option<Clock>;
    fn community_sign_in(&self, req: SignInRequest) -> community_sign_in::Operation; // 含 CommunityGrant + AuthGuard
    fn sync_mihoyo_materials(&self, req: MaterialSyncRequest) -> AccountOperation<BTreeMap<String, u32>>;
}
pub struct NoopMiyoushePort;

// 4) 接缝 B + 可选桌面能力槽
pub trait DesktopHostPort { /* 14 个桌面/进程/安装/扫描器方法，带安全默认实现 */ }
pub struct WorkbenchRuntime {
    pub app_data: Result<AppDataDir, String>,
    #[cfg(target_os = "windows")]
    pub local_db: Result<LocalDb, String>,
    pub miyoushe: Rc<dyn MiyoushePort>,
    pub desktop: Option<Rc<dyn DesktopHostPort>>, // Android 伴随端传 None，自动省略桌面能力
}
```

### 隐藏的实现与取舍
- **高杠杆点**：`MiyoushePort` 彻底脱离 `LocalDb`，一举换来三重收益——`LocalDb` 对外**零明文解密接口**、生产适配器 `NativeMiyousheAdapter` 成为零字段无状态结构体、`tests/.fixture` 的 `check_authorization` 自动收到经真实 SQLite + DPAPI 解密出的 `Authorization`；`AppDataDir` + `ArchiveBucket` + `write_bucket_series` 根除所有 `.with_file_name(...)` 拼接与背包多文件备份样板；`ReadTx` 同时做到编译期和 `SQLITE_OPEN_READ_ONLY` 双重只读保护；`desktop: Option<...>` 天然对齐 ADR-0001。
- **薄弱点**：具名类型偏多；`DesktopHostPort` 仍留着 14 个平铺方法；`LocalDb::open` 缺少方案 B 的瞬时锁自动重试能力；随机源在 Windows 上仍保留了一处 `windows::core::GUID::new()`。

---

## 横向对比：深度、局部性与接缝位置

- **深度（接口处的杠杆）**：方案 A 的接口压缩最激进，单入口承载的**深度**最高（尤其是 `GrantScope`、`DbError`、`GameLaunch` 与 `Option<&dyn GameInstaller>`，每一刀都消掉了真实的状态冗余与重复代码）；但它的 `ReadTx` 通过 `Deref<Target = Connection>` 漏出了底层连接，反而让事务约束退回到运行时。方案 B 和 C 的 `ReadTx`/`WriteTx` 真正守住了编译期只读约束，但方案 B/C 在桌面接缝上都原封不动沿用了 14 个旧方法，没有把同构的目录选择、三套启动方法与 `supports_install` 布尔位收拢掉。
- **局部性（变更聚集在哪里）**：三者都把 SQLite 生命周期、迁移、`Immediate` 写锁、原子写和随机标识收回存储模块内部，使 8 个业务模块和 [tests/.fixture/lib.rs](file:///C:/Users/tyc/code/Genshin-Go/tests/.fixture/lib.rs) 彻底甩掉双轨假状态。差别在于**路径派生与初始化失败恢复**的**局部性**：方案 C 用 `AppDataDir` + `ArchiveBucket` 让所有文件路径与多文件备份系列只在一处定义，改目录布局不必翻遍 6 个模块；方案 B 的 `open_deferred`（`AtomicBool + Mutex`）把「旧 `.dpapi` 文件被临时占用→下次操作自动恢复」的生命周期局部化在 `LocalDb` 内部，而不必让整个工作台重建宿主。
- **接缝位置（决定安全与未来演进）**：这是分水岭。方案 A 和 B 都让米游社远端适配器持有 `LocalDb`，导致一个棘手的连带问题——外部 `tests/.fixture` 为了在 `check_authorization` 中检验已保存 Cookie，迫使 `LocalDb` 不得不对外开放 `pub fn grant` 或 `pub fn load_authorization` 明文凭据读取口。方案 C 把**接缝**挪到「取凭据之后、发请求之前」，让业务模块（`accounts`、`community_sign_in`、`inventory`）从 `LocalDb` 取出最小权限凭据再以值对象交给 `MiyoushePort`。这样 `LocalDb` 的 `pub` 接口彻底不存在任何解密入口，生产米游社适配器变成纯无状态远端实现，测试夹具也天然接到真实 DPAPI 解密结果；再加上 `desktop: Option<Rc<dyn DesktopHost>>`，桌面能力与跨平台能力的切线完全贴合 ADR-0001。

---

## 我的明确建议：以方案 C 为骨架的融合设计

三者之中，**方案 C 的接缝位置最正确**，但照搬方案 C 会错过方案 A 在事务错误、凭据最小读取和桌面方法压缩上的高**杠杆**，也会丢掉方案 B 的启动期可重试初始化与无 `unsafe` 随机数。我建议采用**「方案 C 骨架 + 方案 A 精炼 + 方案 B 生命周期」的融合设计**：

1. **存储与路径模块（取 C 的 `AppDataDir` + B 的可重试一次性初始化 + A 的 `DbError` & `GrantScope`）**
   - 保持 `pub mod local_db` 单一对外入口（内部按子模块拆分路径与原子写、`migrations`、`tx`、`cipher`，减少顶层模块数），公开 `AppDataDir` 与 `LocalDb`：
     - `AppDataDir` 统一派生 `launcher.sqlite3`、`settings.json`、`game-install.json`、`Plugins/`、`plugins-state.json` 及内部 `ArchiveBucket`（含 `write_bucket_series` 覆盖背包多文件备份）。
     - `atomic_write` 统一用中性临时名 `.{file_name}.{pid}.{seq}.tmp`；`random_uuid()` / `random_u32()` 采用方案 A/B 的纯标准库 `RandomState` + 原子计数实现，**零 `unsafe`、零 `windows::core::GUID::new()`**，一举清理 7 处业务与 5 处测试中的 Windows GUID 直调。
     - `LocalDb` 采用 `open(app_data)`（立即初始化，供测试与显式打开）+ `pub(crate) open_deferred(app_data)`（`AtomicBool + Mutex`，生产启动遇旧 `.dpapi` 瞬时占用时不阻断界面、下次操作自动重试，初始化成功后走无锁快路径）。
     - `LocalDb` 的 `pub` 方法只保留 `open`、`app_data`、`load_profile`、`select_uid`、`delete_uid_history`、`save_authorization`、`remove_authorization`——**零 `pub` 凭据解密口，零 `pub` 故障注入后门**。
     - crate 内部：`grant(GrantScope)`（单次短连接按 `DeviceOnly | WebAccount | Community` 最小权限读取，避免无谓 DPAPI 解密与双次开库）、`read(&ReadTx)`（编译期不可写 + `SQLITE_OPEN_READ_ONLY` + `query_only=ON`）、`write(&mut WriteTx)`（`WriteTx: Deref<Target = ReadTx>`，强制 `Immediate` + `busy_timeout=5s` + `secure_delete=ON`）与 `DbError`（业务 store 内直接 `?`，同时提供 `uid_exists` / `is_current_authorization` / `ensure_uid_space` / `ensure_active_uid` / `snapshot` 与 `#[cfg(test)] TempDb`）。

2. **接缝 1：跨平台 `MiyoushePort`（直接采用方案 C，不采用方案 A 的 `QrChallenge` 闭包）**
   - 7 个平铺方法（均带离线默认实现 + `NoopMiyoushePort`），完全不持有 `LocalDb`，由 `accounts` / `community_sign_in` / `inventory` 经 `LocalDb::grant(...)` 同步读取最小凭据后传入值对象（含 `SignInRequest` + `AuthGuard`、`MaterialSyncRequest`）。
   - 不选方案 A 的 `QrChallenge` 是因为平铺的 `create_qr(device_id)` / `poll_qr(qr)` / `verify_uid(auth, device_id)` 更符合无状态适配器模型，避免在夹具里为每次扫码手工装箱闭包与克隆多个 `Signal`。

3. **接缝 2：Windows `DesktopHost` + 可选 `GameInstaller`（取 A 的语义压缩 + B 的单 trait 零间接转发 + C 的可选能力槽）**
   - 不照搬方案 A 把目录与运行拆成 3 个嵌套子 trait，也不照搬方案 B/C 保留 14 个冗余方法，而是收拢为 **1 个 9 方法 `DesktopHost`（读默认空、写 fail-closed + `NoopDesktop`）+ 1 个 2 方法可选 `GameInstaller`**：
     ```rust
     pub trait DesktopHost {
         fn discover(&self) -> Result<Vec<PathBuf>, String> { Ok(Vec::new()) }
         fn load_default(&self) -> Result<Option<PathBuf>, String> { Ok(None) }
         fn save_default(&self, _directory: &Path) -> Result<(), String> { ... }
         fn validate(&self, _directory: &Path) -> Result<PathBuf, String> { ... }
         fn pick_directory(&self, _purpose: DirectoryPurpose) -> DirectoryChoice { ... }
         fn launch_game(&self, _directory: &Path, _plugins: &[PathBuf]) -> GameLaunch { ... }
         fn open_directory(&self, _directory: &Path) -> Result<(), String> { ... }
         #[cfg(target_os = "windows")]
         fn start_scanner(&self, _program: &Path) -> ScannerLaunch { ... }
         fn installer(&self) -> Option<&dyn GameInstaller> { None } // pending() / install()，消灭 supports_install
     }
     ```
   - `LayoutDesktop` 在 [src/launcher/tests.rs](file:///C:/Users/tyc/code/Genshin-Go/src/launcher/tests.rs) 中只需实现 3 行（`discover` / `load_default` / `validate`），无需 `directories() -> &dyn DirectoryHost` 转发；`LauncherHost`（或 `WorkbenchRuntime`）采用方案 C 的 `desktop: Option<Rc<dyn DesktopHost>>`，天然对齐 ADR-0001；游戏插件从 `AppDataDir` 派生路径并在模块内部直调 `plugins::remote`，彻底清除 3 个零覆写插件方法。

4. **严格落实现有 Q8 决议（不用只读文件技巧污染夹具）**
   - 三个子方案都提议在 `tests/.fixture` 里靠切换 SQLite 文件只读属性来模拟「续期写入失败保留旧账号」，但这条做法依赖 OS 文件只读属性与析构恢复，容易在异常中断时遗留不可删临时目录。
   - 严格按我们 Q8 已确认的方案收口：**保留 `tests/.fixture` 全部真实 SQLite 场景**（多 UID、并发竞争写入 CAS、重启恢复、真实凭据 `check_authorization`、GGScanner 同库写入），并把「续期写入失败保留原账号」这一条故障注入交互断言迁到 crate 内部 `#[cfg(test)]`（使用 `LocalDb::open_with_cipher` + `FailingCipher` 确定性触发），彻底实现零 `pub` 后门且零文件系统权限技巧。

---

你是否认同直接按这套**融合设计**（C 的接缝与目录模型 + A 的 `GrantScope`/`DbError`/桌面方法压缩 + B 的可重试初始化与纯标准库随机源 + Q8 内部故障测试）进入详细实施计划并开始重构？如果对其中任何一点（例如是否保留 `storage` 与 `local_db` 合并、`DesktopHost` 的 `launch_game` 合并粒度、或是否保留 `.fixture` 中的只读失败场景）有不同偏好，请直接指出。

## 14. User

ok

## 15. Assistant

开工前检查 `git status --porcelain` 发现工作区已有以下未提交改动（与本轮插件页样式/三列布局调整相关）：

- [src/launcher.rs](file:///C:/Users/tyc/code/Genshin-Go/src/launcher.rs)（将 `ACCENT` / `SURFACE` / `NAV_ACTIVE_BG` / `NAV_ACTIVE_INK` 调整为 `pub(crate)`）
- [src/launcher/tests.rs](file:///C:/Users/tyc/code/Genshin-Go/src/launcher/tests.rs)（新增插件设置三列布局断言 `assert_three_setting_columns`）
- [src/plugins.rs](file:///C:/Users/tyc/code/Genshin-Go/src/plugins.rs)（插件页按钮、开关与设置项样式微调）

按协作指引先确认一下：这三处改动是否属于你的既有变更、需要保留并在其之上叠加本次重构？（确认后我将直接开始落地并在交付说明中标注混合改动文件范围。）

## 16. User

我已整理这些变动
