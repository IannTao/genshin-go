# 项目协作指引

仅保留自动化门禁（`Cargo.toml` lints、`scripts/check-static.ps1`、`scripts/check-windows.ps1` 与单元测试）无法捕捉的协作与领域指针。

## 工作区与验证

- 使用中文沟通，以当前源码与配置文件为准；涉及运行、打包或 TSX 入口时查 `README.md`。
- 开工前运行 `git status --porcelain`，勿覆盖非本人改动；不要修改 `.nsh/`、`target/`、`tests/.fixture/.nsh/`、`tests/.fixture/target/` 生成目录。
- 全量验收：`./scripts/check-windows.ps1`；快速门禁：`./scripts/check-static.ps1`；增量开发：`cargo fmt`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、`cargo test --locked --lib <filter>`。
- 长跑全量检查前先 `./scripts/target-usage.ps1`；对不再使用的工作区执行 `./scripts/clean-targets.ps1 -Apply -Worktree <路径>`（默认只列出）。

## 实证保留的判断性规范（按需读取）

- **业务术语与架构决策**：探索业务代码或撰写玩家文案前阅读 [GLOSSARY.md](GLOSSARY.md) 与相关 [docs/adr/](docs/adr/)；严格使用术语表规范名称并避免其排除词，与既有 ADR 冲突时显式指出而非静默覆盖。
- **判断性代码标准**：[CODING_STANDARDS.md](CODING_STANDARDS.md)。
- **Issue 跟踪**：GitHub 仓库 `IannTao/genshin-go`，见 [docs/agents/issue-tracker.md](docs/agents/issue-tracker.md) 与 [docs/agents/triage-labels.md](docs/agents/triage-labels.md)。
- **低频专项手册（仅对应任务触发时读取）**：新需求立项见 [docs/agents/workflows/new-feature.md](docs/agents/workflows/new-feature.md)；游戏更新后刷新只读代理偏移见 [docs/agents/workflows/game-offset-refresh.md](docs/agents/workflows/game-offset-refresh.md)。
