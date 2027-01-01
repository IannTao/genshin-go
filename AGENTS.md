# 项目协作指引

仅保留自动化门禁无法捕捉的协作、操作与领域指针。

## 工作区与验证

- 使用中文沟通，以当前源码与配置文件为准；运行、打包或 TSX 入口见 [README.md](README.md)。
- 开工前运行 `git status --porcelain`，勿覆盖非本人改动；不要修改 `.nsh/`、`target/`、`tests/.fixture/.nsh/`、`tests/.fixture/target/` 生成目录。
- 开发默认 `./scripts/check-windows.ps1 -Fast`，按改动面用 `-Changed`，合并前跑一次全量 `./scripts/check-windows.ps1`；参数/工具链降级见脚本帮助与 [README.md](README.md)。轻量门禁 `./scripts/check-static.ps1`。
- 构建默认值以 `.cargo/config.toml` 为准（见 [build-config.md](docs/performance/build-config.md)，历史实测基准，非规则源）；长跑前 `./scripts/target-usage.ps1`，清理用 `./scripts/clean-targets.ps1 -Apply -Worktree <路径>`。
- **Worktree 运行隔离**：worktree/打包构建只能经 `./scripts/dev-launch.ps1` 启动；禁止直接双击、默认数据目录或绕过脚本；不得启动真实游戏、运行真实安装器/卸载器或写真实数据目录（`launcher.sqlite3` 等）；见 [docs/dev-isolation.md](docs/dev-isolation.md)。
- **内置抓包安全边界**：真实抓包 dump、登录流量、令牌/账号数据不入库；不编造协议字段、偏移或证据；注入白名单未验证前保持失败关闭（`capture-game-update`、[ADR-0012](docs/adr/0012-builtin-packet-capture.md)）。

## 判断性规范与按需阅读

- **术语与决策**：探索业务代码或写玩家文案前读 [GLOSSARY.md](GLOSSARY.md) 与 [docs/adr/](docs/adr/)；用规范名称并避开排除词，ADR 冲突显式上报。
- **判断性代码标准**：[CODING_STANDARDS.md](CODING_STANDARDS.md)。
- **历史证据**：[docs/validation/](docs/validation/README.md)、[docs/specs/](docs/specs/README.md)、[docs/performance/](docs/performance/README.md) 仅作历史证据/基准（非规则源），冲突时以现行规范与门禁为准。
- **UI/UX**：修改或评审 `ui/` 或 `crates/workbench/src/` 前读 [DESIGN.md](DESIGN.md) 与 `nsh-design-guides`；真实截图核验 `./scripts/capture-ui.ps1 -Seeded`（`1920×1280` 双主题），流程见 `ui-design-workflow`。
- **架构与护栏**：按触发词查 [docs/architecture/README.md](docs/architecture/README.md)（权威文档/唯一 seam/C1–C9）；Seam/删除测试见 [seams.md](docs/architecture/seams.md) 与 [seam-review-checklist.md](docs/agents/seam-review-checklist.md)；测试隔离见 [testing-seams.md](docs/agents/testing-seams.md) 与 [ADR-0005](docs/adr/ADR-0005-production-test-isolation.md)。规则由 `scripts/check-*.ps1` 与架构单测执行，报错即修复指引；新反模式先补规则再修票，禁止 allowlist、删规则或跳过门禁。
- **Issue 跟踪**：仓库 `IannTao/genshin-go`，流程/标签见 [issue-tracker.md](docs/agents/issue-tracker.md) 与 [triage-labels.md](docs/agents/triage-labels.md)；开票默认只登记/拆分，不自动实现。
- **低频手册**：新需求 [new-feature.md](docs/agents/workflows/new-feature.md)；并行/评审 [parallel-development-playbook.md](docs/agents/parallel-development-playbook.md)、[reviewer-checklist.md](docs/agents/reviewer-checklist.md)；代理偏移 [game-offset-refresh.md](docs/agents/workflows/game-offset-refresh.md)。
- **技能与权威顺序**：索引 [.agents/skills/README.md](.agents/skills/README.md)（`nsh`、`nsh-design-guides`、`ui-design-workflow`、`rust-skills`、`capture-game-update`、UI/UX 设计方法）；冲突时以 `Cargo.toml`、`scripts/check-static.ps1`、`DESIGN.md`、`CODING_STANDARDS.md` 为准，设计规则按索引权威顺序上报 owner。
