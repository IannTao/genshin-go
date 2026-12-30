# 项目协作指引

仅保留自动化门禁（`Cargo.toml` lints、`scripts/check-static.ps1`、`scripts/check-windows.ps1` 与单元测试）无法捕捉的协作与领域指针。

## 工作区与验证

- 使用中文沟通，以当前源码与配置文件为准；涉及运行、打包或 TSX 入口时查 `README.md`。
- 开工前运行 `git status --porcelain`，勿覆盖非本人改动；不要修改 `.nsh/`、`target/`、`tests/.fixture/.nsh/`、`tests/.fixture/target/` 生成目录。
- 开发中默认快检：`./scripts/check-windows.ps1 -Fast`（只跑 Clippy 与 `cargo test --locked --lib`，跳过静态、脚本离线与 NSH 阶段）；全量验收只在本地合并前跑一次：`./scripts/check-windows.ps1`（结尾打印各阶段耗时汇总）；按改动面分级：`./scripts/check-windows.ps1 -Changed`（纯文档/脚本只跑静态与脚本自测，纯 `ui/` TS/TSX 跳过 Rust Clippy/单测只跑静态与 NSH，涉及 Rust/Cargo/夹具或未知范围自动回退全量；`-PlanOnly` 仅预览，`-BaseRef` 可指定基线）；可选 `./scripts/check-windows.ps1 -OnlyNsh -ParallelNsh` 用独立子进程并行运行根项目与隔离夹具 NSH 阶段（默认已并行，`-SerialNsh` 强制串行；`-Fast` 跳过 NSH，`-Filter` 只跑根项目不并行，详见脚本帮助与 `README.md`）；更轻的增量门禁：`./scripts/check-static.ps1` 或直接 `cargo fmt`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、`cargo test --locked --lib <filter>`。
- 可选本地工具链按存在性优雅降级：`cargo-nextest` 实测在 Windows 进程开销更大，脚本只探测展示、仍用 `cargo test --locked --lib`；`sccache` 默认不启用，可 `./scripts/check-windows.ps1 -UseSccache` 显式开启（未安装会提示）；`lld-link` 切换会改变 Cargo 指纹触发全量重建，不自动启用；CI 与未安装工具的机器行为不变。未设置 `CARGO_TARGET_DIR` 且 `tests/.fixture/target/` 不存在时（串行与默认并行均适用），脚本让隔离夹具复用根项目 `target/` 编译缓存；已有独立 `target/` 时保持各自独立 `target/`；测量与结论见 [docs/performance/check-windows.md](docs/performance/check-windows.md)。
- 长跑全量检查前先 `./scripts/target-usage.ps1`；对不再使用的工作区执行 `./scripts/clean-targets.ps1 -Apply -Worktree <路径>`（默认只列出）。
- 构建默认值以仓库根 `.cargo/config.toml` 为准：`jobs = 10` 是有意给 20 线程机器留余量（多个 worker 各自冷编译时避免抢满），dev/test 的 `debug = 1` 只保留行号级调试信息以缩小 `target/` 与链接 IO；临时提高并行用 `CARGO_BUILD_JOBS`，临时需要完整调试变量用 `CARGO_PROFILE_DEV_DEBUG=2`。依据与实测数字见 [docs/performance/build-config.md](docs/performance/build-config.md)。
- **Worktree 运行隔离**：worktree 构建只能通过 `./scripts/dev-launch.ps1` 启动（自动设置临时隔离 `GENSHIN_GO_DATA_DIR` 与 `APPDATA`，可传 `-DataDir`/`-Build`/`-DryRun`）；禁止直接双击、默认数据目录运行或绕过脚本启动 worktree/packaged 构建；不要启动真实游戏或写真实游戏目录/真实数据目录，不要运行真实安装器/卸载器。原理、隔离检查清单与仍共享的路径（游戏目录、Program Files 暂存）见 [docs/dev-isolation.md](docs/dev-isolation.md)。

## 实证保留的判断性规范（按需读取）

- **业务术语与架构决策**：探索业务代码或撰写玩家文案前阅读 [GLOSSARY.md](GLOSSARY.md) 与相关 [docs/adr/](docs/adr/)；严格使用术语表规范名称并避免其排除词，与既有 ADR 冲突时显式指出而非静默覆盖。
- **判断性代码标准**：[CODING_STANDARDS.md](CODING_STANDARDS.md)。
- **UI/UX 规范**：修改或评审 `ui/`（TSX 界面与 [ui/design/tokens.ts](ui/design/tokens.ts)、[ui/design/components.tsx](ui/design/components.tsx) 共享设计系统）或 `crates/workbench/src/` 原生桥接层前阅读 [DESIGN.md](DESIGN.md)，并用 `./scripts/capture-ui.ps1 -Seeded` 核验 `1920×1280` 宽屏浅/深双主题真实截图（规范与验收清单见 `nsh-design-guides`，方向探索与视觉评审流程见 `ui-design-workflow`）。
- **原生响应式发布与 TSX 订阅**：任何原生桥接、订阅 store、Notice/tone 或监听器改动先读 [docs/architecture/reactive-bridge.md](docs/architecture/reactive-bridge.md)；Rust 只经 `crates/workbench/src/reactive_bridge.rs` 发布纯快照，TSX 只经 `ui/shell/native-store.ts` / `native-stores.ts` 订阅并共享壳层单订阅，禁止手写 `BridgeSlot`/`ListenerSlot`、revision 递增、重复 tone 映射或 `delivered`/`token`/`active` 竞态守卫。
- **官方图标/图片槽位**：任何图标解析、缓存或 UI 图标槽位改动先读 [docs/architecture/icon-pipeline.md](docs/architecture/icon-pipeline.md)，只通过 `IconRef` / `ui/iconLoader.ts` / `NativeIcons` 接入共享缓存，禁止页面自建图标 Map 或桥接自建 `ImageCache`。
- **圣遗物快照与分层读 seam**：修改圣遗物快照、属性投影、圣遗物分析/配装/筛选/规划或数据库读路径前先读 [docs/architecture/artifact-model.md](docs/architecture/artifact-model.md)，只通过 `inventory::snapshot` / `ArtifactSnapshotEntry` 与 `genshin-data::keys` 标签来源读取，禁止在 `local_db.rs` 写领域 SQL、禁止新增 `artifacts_json` 解析或反解 `Value`、禁止复制中文词条标签与影子表。
  - **文案红线（零注释性 UI 文案）**：任何新增或改写 `ui/` 文案及 `crates/workbench/src/` 桥接用户文案，禁止复述标题的副标题、替明显控件写“点击/开启后/保存后……”说明、泄露 UID 隔离/缓存/懒加载/离线占位/默认折叠/开发环境等实现细节、以及说教型空态段落；空态只保留简洁原因 + 唯一主 CTA，`ConfirmDialog.description` 只写高危对象/不可逆范围/数据保留说明，错误与禁用原因保持一短句可操作。规范与正反例见 [DESIGN.md](DESIGN.md) §06.4，由 `./scripts/check-static.ps1` 零豁免门禁与 `-SelfTest` 离线正反用例兜底；评审时逐句执行“删除复述/说明书/实现细节/说教”四问。
- **Issue 跟踪**：GitHub 仓库 `IannTao/genshin-go`，见 [docs/agents/issue-tracker.md](docs/agents/issue-tracker.md) 与 [docs/agents/triage-labels.md](docs/agents/triage-labels.md)。
- **米游社 game_record 共享客户端**：修改 `crates/core/src/miyoushe` 的 `daily_note`/`game_record` 或 `crates/workbench/src/daily_note.rs` 前先读 [docs/architecture/miyoushe-record-client.md](docs/architecture/miyoushe-record-client.md)；协议版本、请求头、设备指纹或风控码变更必须一次覆盖全部 `game_record` 端点并更新共享契约测试，禁止新增第二份版本常量、header 数组或进程级 `OnceLock` 缓存。
- **低频专项手册（仅对应任务触发时读取）**：新需求立项见 [docs/agents/workflows/new-feature.md](docs/agents/workflows/new-feature.md)；并行开发/评审/队列手册见 [docs/agents/parallel-development-playbook.md](docs/agents/parallel-development-playbook.md)；游戏更新后刷新只读代理偏移见 [docs/agents/workflows/game-offset-refresh.md](docs/agents/workflows/game-offset-refresh.md)。
- **项目内技能（`.agents/skills/`）**：纯 Rust NSH 开发见 [nsh](.agents/skills/nsh/SKILL.md)（已裁 TSX）；唯一 UI 规范、动效频率闸门与验收清单见 [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md)；UI 设计方向探索、并排对比与真实截图视觉评审工作流见 [ui-design-workflow](.agents/skills/ui-design-workflow/SKILL.md)（不定义规范数值，规范与验收清单仍以 `nsh-design-guides`/`DESIGN.md` 为准）；底层 Rust 代码质量规则索引见 [rust-skills](.agents/skills/rust-skills/SKILL.md)；游戏版本更新后定位与修复内置抓包失败（Oodle 压缩、登录/协议字段、回归验证）见 [capture-game-update](.agents/skills/capture-game-update/SKILL.md)。与本仓库既有约束冲突时，以 `Cargo.toml`、`scripts/check-static.ps1`、`DESIGN.md`、`CODING_STANDARDS.md` 为准。
