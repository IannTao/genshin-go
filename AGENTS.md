# 项目协作指引

## 入口与边界

- 使用中文沟通。以当前源码与配置文件为准；仅在涉及运行、打包或新增 TSX 入口时查阅 `README.md`。
- 工作区按层次拆分：`crates/core`（无 UI 的领域、存储、抓包与服务）、`crates/workbench`（共享 NSH UI）、`crates/agent`（游戏内代理）与 `crates/proxy-protocol`（共享线格式）；平台应用入口在 `apps/desktop`。
- `crates/workbench/src/lib.rs` 定义共享 UI 根组件 `App`，并通过 `#[native_module("genshin-go/workbench")]` 注册供 TSX 使用的组件；`apps/desktop/src/lib.rs` 重新导出 `App`，并以 `#[native_module("genshin-go/native")]` 注册 `nsh.json` 的 `root`。
- `apps/desktop/src/main.rs` 是桌面原生启动入口，修改平台逻辑时保留各平台条件编译边界。默认入口保持 Rust UI；新增 TSX 入口见 `README.md` 的 “Adding a TSX entry”。
- `.nsh/`、`target/`、`tests/.fixture/.nsh/`、`tests/.fixture/target/` 是生成目录，修改源码与根目录配置而非生成产物；递归检索时排除这些目录；升级 NSH 时保持 `nsh-*` 依赖与 `nsh` CLI 版本一致。
- Windows 缺少 `rg` 时，用 `git grep -n` 定位已跟踪源码，用 `git log -G` 查找旧格式或旧路径。
- 修改工作区文件一律使用 `edit` / `write` 工具，不要用 shell（`Set-Content`、`Out-File`、`Add-Content`、`sed -i`、`tee`、`>` 重定向）写入；生成物或批量脚本产物除外。
- 文件查找用 `glob`、内容检索用 `grep`、读文件用 `read`；确需 shell 时写成单条可直接白名单的命令（如 `Get-ChildItem -Recurse -Directory -Filter <name>`），不用 PowerShell 管道（`Get-ChildItem | ForEach-Object { ... } | Select-Object`）二次筛选：shell 白名单逐条匹配管道中的每个 cmdlet，未命中即触发授权弹窗，且扫描器看不进脚本块。

## 验证

- 全量验收入口：`./scripts/check-windows.ps1`（完整检查步骤见脚本本身）。
- 增量开发按需运行 `cargo fmt`、`cargo test --locked --lib <filter>`、`./scripts/check-windows.ps1 -OnlyNsh -Filter <pattern>` 或 `nsh check`。
- 长跑全量检查前先 `./scripts/target-usage.ps1`；对不再使用的工作区执行 `./scripts/clean-targets.ps1 -Apply -Worktree <路径>`（默认只列出）。

## 规范与工作流指针

- **开工前工作区检查**：先运行 `git status --porcelain`；发现非本人改动时先确认归属，再在既有改动之上叠加修改，并在交付说明中注明混合的文件范围。
- **新需求立项 / 需求访谈 / 拆票**：先读取并遵循 [.agents/skills/genshin-go-workflow/SKILL.md](.agents/skills/genshin-go-workflow/SKILL.md)；执行已有 Issue 时不进入此流程。
- **客户端更新后代理偏移失效**：先读取并遵循 [.agents/skills/game-offset-refresh/SKILL.md](.agents/skills/game-offset-refresh/SKILL.md)，用只读探针重新核验后再改偏移。
- **Issue 跟踪与回写**：仓库 `IannTao/genshin-go`，读取与回写规则见 [docs/agents/issue-tracker.md](docs/agents/issue-tracker.md)；标签映射见 [docs/agents/triage-labels.md](docs/agents/triage-labels.md)。
- **领域术语与架构决策**：单领域布局（`GLOSSARY.md` 与 `docs/adr/`），读取规则见 [docs/agents/domain.md](docs/agents/domain.md)。
- **模块与文档索引**：查找权威规格、评审稿或源码入口时查阅 [docs/agents/workspace-map.md](docs/agents/workspace-map.md)。
- **代码审查（`code-review` 阶段读取）**：判断性规范见 [CODING_STANDARDS.md](CODING_STANDARDS.md)（机械门禁见 `Cargo.toml`、`crates/workbench/src/launcher/tests.rs` 与 `scripts/check-windows.ps1`）。
- **UI 审查与精修（改 `crates/workbench` 界面前后读取）**：审查词汇、P0–P3 自检与交付报告格式见 [.agents/skills/ui-review/SKILL.md](.agents/skills/ui-review/SKILL.md)。
