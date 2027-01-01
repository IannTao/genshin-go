# 并行开发手册（协调者 / worker 共同遵守）

本手册固化 2026-12-27 复盘形成的并行节奏与门禁纪律，并纳入复盘改进项（设计稿入库、唯一集成窗口门禁、长任务阻塞包装与发布同步）。目标是让多条 UI 页面票同时推进时不抢共享文件、不重复跑全量门禁、不把 UI/UX 评审拖到队列末尾；与 `AGENTS.md`、`DESIGN.md`、`scripts/check-static.ps1` 冲突时，以这些既有规范为准。

## 1. 前置票与 3 lane

- **先做前置票，再铺页面票**：共享原语（`ui/design/`）、顶栏通知中心（`ui/shell/`）与数据资产基础设施（`crates/genshin-data-gen`、共享资产、桥接契约）先拆成独立前置票；它们决定后续页面的公共接口与视觉基线。
- **页面票按文件边界并行**：前置接口定稿后，页面票按 `ui/<page>/`、桥接模块与独立测试文件的边界铺成 3–4 条并行 lane（例如 3–4 个 worker 同时做不同页面），不同 lane 不修改同一页面目录或同一共享文件。
- **页面票模板固定要求**：
  - 只动本页目录（`ui/<page>/`、对应桥接文件与只读共享原语）及其独立测试文件；
  - 写清独立测试文件路径（`tests/.fixture/tsx-<page>-*.test.tsx`、`tests/.fixture/.windows/tsx-<page>-*.test.tsx`），不得要求在 `App.test.tsx` 尾部追加；
  - 写清依赖的前置票与允许复用的共享原语/资产，禁止顺手改 `ui/design/`、`assets/`、`crates/genshin-data-gen` 等共享范围；
  - UI 页面票开工前先读 `docs/design/` 中对应模块的定稿 HTML 与 `docs/design/README.md` 概览，按定稿对照实现与验收。
  - 每张 worker spec 必须从 [worker-spec-template.md](worker-spec-template.md) 复制「防漂移必读」与「禁止模式」模板：按图标/响应式/Profile/强类型/圣遗物/夹具/米游社/背包/trait+重导出+核心读查询触发领域点名架构文档与 [seam-review-checklist.md](seam-review-checklist.md)，并写清允许删除对象与测试位置；worker 报告固定回答「删除了什么、加了什么护栏、保留/新增 seam 的删除测试结论」。
- **不要等前置全部合并才准备**：前置票还在 review/合入时，页面票的 spec、Issue、分支与 worktree 就可以先准备好；只有最终 rebase/合入依赖前置 commit，避免空等。

## 2. 共享资产与冲突纪律

- **生成物只能由生成流程/脚本产生**：`assets/encyclopedia-v3.json`、`assets/encyclopedia-v3.json.deflate`、`assets/game-data-v2.json`、`assets/game-data-v2.json.deflate`、`assets/official-icon-overrides.json` 只能由 `genshin-data-gen build/pack`、`scripts/refresh-official-icon-overrides.mjs` 与 `scripts/update-game-data.ps1` 等既有生成/发布流程产出或更新。**任何 UI 票未获授权不得直接手改这些文件、`crates/genshin-data-gen` 或 `crates/genshin-data/` 共享资产**；需要修正数据、字段或图标映射时，单独开前置/数据票并走生成与校验链路。
- **共享资产集中在前置数据票一次完成**：图标映射、百科资产与官方 override 的增删改集中到同一数据票处理，页面票只消费，不并行触碰同一 JSON/deflate。
- **合并后发布同步**：合并改变 `assets/encyclopedia-v3.json` / `assets/encyclopedia-v3.json.deflate` / `assets/official-icon-overrides.json` / `assets/game-data-v2.json` / `assets/game-data-v2.json.deflate` 时，合并后必须用仓库资产一键同步脚本重新发布 `genshin-db` 资产并回读 SHA-256，否则 nightly `verify-data-packs` 会失败。脚本为 `scripts/publish-encyclopedia-v3.ps1`：`-FromRepoAssets` 参数落地后改用 `./scripts/publish-encyclopedia-v3.ps1 -FromRepoAssets -Apply`（若该参数尚未合并，先按现有 `dist/` 流程发布，或等待参数合并后补执行）；发布后必须回读文件 SHA-256 并确认旧资产并存，不手改发布产物。
- **设计稿已纳入版本库**：`docs/design/` 下的 `README.md`、顶层 13 份定稿 HTML、`shared/`、`tools/` 与 `archive/` 16 份历史稿均已纳入 git 跟踪（已跟踪的 `icons/`、`screenshots/` 与 `filter-toolbar-audit.md` 保持不变）；fresh worktree 直接读取权威设计稿，不再依赖主仓未跟踪文件。UI 票必须读取对应 HTML 对照；`inventory-uiux-review-v3.html` 的武器类型筛选已补齐「双手剑」笔误（全类型/单手剑/双手剑/长柄武器/弓/法器 6 项）。
- **每个页面新增独立测试文件**：优先新增 `tests/.fixture/tsx-<page>-*.test.tsx`（真实 Windows 交互放 `tests/.fixture/.windows/tsx-<page>-*.test.tsx`），不要都堆进巨型 `App.test.tsx`；`App.test.tsx` 只保留必要的最小改动，降低并行 rebase 冲突。
- **自动门禁兜底**：`scripts/check-static.ps1` 会自动运行 `scripts/verify-generated-assets.mjs`，校验 `encyclopedia-v3.json` 与 `.deflate` 逐字节解压一致及末尾 checksum、`official-icon-overrides.json` 仅使用官方信任主机 HTTPS 图片，以及圣遗物 `twoPieceEffect` 与成就 `commission` 字段约束；不要绕过或手改校验脚本/资产来“修绿”。
- **架构适应度函数零豁免（#346）**：`scripts/check-static.ps1` 自动运行 `scripts/check-architecture.ps1`（C1–C8：图标/响应式/Profile 阈值与修订、强类型契约、圣遗物/`local_db`、生产隔离、米游社共享客户端、文档/索引/AGENTS 指针）、`scripts/check-seams.ps1`（C9：纯透传重导出/单实现 `dyn` trait/`read_preset` 主键 SQL 与查询计划）、`scripts/check-dead-code.ps1`（死代码/Inventory 规模/零调用或已删除设计原语）、`scripts/check-native-types.ps1 -Check` 与 `nsh check`；新增/修改架构边界必须同时更新对应 `docs/architecture/*.md`（含 [seams.md](../../docs/architecture/seams.md)）、[docs/architecture/README.md](../../docs/architecture/README.md) 与本清单/guard。失败信息必须指向修复文档或生成命令，禁止加 allowlist 或删规则修绿。

## 3. 门禁与 Wave 节奏

- **单票开发期按票分级快检**（worker 在分支内完成，**单票不跑完整 `./scripts/check-windows.ps1`**）：
  - 通用：`./scripts/check-static.ps1`（已含架构护栏 C1–C8、死代码/规模、类型漂移、`nsh check`）；改 UI 时再加 `./scripts/capture-ui.ps1 -Seeded` 采集并核对浅/深双主题状态截图；
  - 触及 Rust/桥接：`./scripts/check-windows.ps1 -Fast`（Clippy + `cargo test --lib`，覆盖 Rust 架构 guard）与受影响的夹具/隐藏 `.windows` 测试（可用 `./scripts/check-windows.ps1 -OnlyWindowsTests` 定向验证）；
  - 纯文档/脚本：`./scripts/check-static.ps1` + 对应脚本 `-SelfTest`（含 `check-architecture.ps1`、`check-seams.ps1`、`check-dead-code.ps1` 与 `check-static.ps1` 的 `-SelfTest`，`check-windows.ps1` 离线自测阶段会显式复核 seam/死代码自测）；
  - 纯 `ui/` TS/TSX：`./scripts/check-windows.ps1 -Changed`（必要时 `-OnlyNsh`）并运行受影响 `.windows` / 夹具测试，避免无关全量 Rust 阶段。
- **Wave 内按序 rebase**：同一 Wave 各票在独立分支/开发 worktree 完成并通过自身快检与 UI/UX 评审后，按依赖顺序 rebase 合到最新集成分支/暂存分支；普通 rebase 或小改动后只复跑 `./scripts/check-static.ps1` + 受影响定向测试，不重跑完整全量门禁。
- **唯一集成窗口在最终 HEAD 跑一次全量**：同一 Wave 全部合入集成分支后，由协调者指定的唯一集成窗口在最终 HEAD 上独占运行一次完整 `./scripts/check-windows.ps1`，通过后一次推 `main`。禁止多个集成窗口并行运行全量门禁（`check-windows.ps1` 内置互斥锁作为兜底，但不得依赖锁排队）；失败时回退给对应票修复，只让受影响的票与集成窗口补跑，不把全量负担摊给每票。
- **全量必须等结果再收尾**：集成窗口发起的 `check-windows.ps1` 必须等退出码与阶段耗时汇总出来后再 `worker_done`/汇报；不要在长跑检查仍在进行时提前结束 worker（长任务必须按第 6 节使用 `scripts/run-blocking.ps1` 等待，禁止后台未结束先结束回合）。
- **隐藏 `.windows` 已纳入统一门禁**：根 `*.test.tsx` 按文件独立 `GENSHIN_GO_DATA_DIR` 运行；根 `.windows/*.test.tsx` 与 `tests/.fixture/.windows/*.test.tsx` 在独立串行阶段逐个文件运行 `nsh test <file> --target windows -j 1`，每文件隔离 `GENSHIN_GO_DATA_DIR`/`APPDATA` 并清理临时目录与 `_capture_ui_*` 文件（详见 [testing-seams.md](testing-seams.md)）。真实窗口测试不要并行互抢焦点或共享数据目录。
- **现有开关**：`-Fast`（仅 Clippy + 单元测试）、`-Changed`（按改动面分级，`-PlanOnly` 预览、`-BaseRef` 指定基线）、`-OnlyNsh`、`-OnlyWindowsTests`（只跑隐藏 `.windows` 串行阶段做定向验证）、`-ParallelNsh`（根项目与隔离夹具 NSH 阶段用独立子进程并行，保持各自独立 `target/`）、`-Filter`（遍历根 `*.test.tsx` 按过滤名运行，不并行）、`-SelfTest`（范围分类离线用例）。`-ParallelNsh` 的实际默认行为与后续新增开关以 `./scripts/check-windows.ps1` 脚本帮助及 `README.md` 为准。

## 4. UI/UX 评审流水线

- **分支完成即送审**：worker 完成实现、自检与真实截图后立刻向 UI/UX 负责人发送评审请求，不必等合并进 `main`；评审可与集成窗口并行。审阅 agent 按 [reviewer-checklist.md](reviewer-checklist.md) 与 [seam-review-checklist.md](seam-review-checklist.md) 先跑机械检查（`check-static` 含 `check-seams`/`check-dead-code` 与两者 `-SelfTest`），再审查判断性标准（第二份真相源、只测 helper、假 seam、缓存键遗漏 revision、bool 数据版本、删除测试与新 seam、单实现 dyn trait/纯透传重导出/全 UID 核心查询），发现新反模式先补规则再修票。
- **设计稿与截图证据**：设计稿已纳入 `docs/design/` 作为设计对照真源（规范与验收按 [DESIGN.md](../../DESIGN.md)「权威来源与冲突仲裁」执行），UI 票必须读取对应 HTML 对照；关键状态截图矩阵见 `docs/design/screenshots/README.md`。评审请求固定包含 Issue 编号/链接、commit SHA、截图目录（`./scripts/capture-ui.ps1 -Seeded` 的默认浅/深主题 `1920×1280` 截图，以及关键状态 `active` / `empty` / `degraded` / `narrow` 的证据）、门禁摘要（`check-static`、受影响 `-Fast`/`.windows`/夹具测试、脚本自测的实际结果）。
- **硬阻断（必须修后才能合入）**：违反全站硬规则（`DESIGN.md`/共享原语/颜色单源/字号/间距/圆角/伪图标/文案红线）、对比度不达标、有图必显未满足、内容遮挡/截断、数据契约或交互语义错误。发现问题直接回退给该票 worker 修复。双主题对比断言可复用 `tests/.fixture/tsx-primitives-wave1.test.tsx` 的 `channelLuminance`/`contrastRatio`/`resolvedColor` 辅助与 `tests/.fixture/.windows/tsx-encyclopedia-redesign.test.tsx` 的深浅主题切换断言模式，不引入新依赖。
- **非阻塞建议进统一 polish 池**：不影响硬规则与数据契约的视觉润色建议统一记录到 polish 池，由后续批量票集中处理，避免阻塞当前 Wave。
- **评审额度不可用时**：协调者先完成自动化门禁与截图抽检，并在队列/交接记录中明确标注「待补审」及已抽检范围；额度恢复后优先补审，不要把补审拖到队列末段或直接跳过。

## 5. 队列与 worker 生命周期

- **队列状态机**：`ready → working → review → full-gate → merged`。只有当前状态对应的动作完成才推进；`full-gate` 仅在唯一集成窗口对整 Wave 执行，单票不占用。
- **Stall watchdog**：worker 超过 10 分钟无进度更新（`task-update`/会话活动）时先 `worker-read` 确认其是否仍在有效执行或等待外部；确认卡死/无响应则 `worker-stop` 后重开该票（复用原分支/最新 worktree），不要干等 30 分钟或让整个 Wave 停摆。
- **修复复用既有分支与 worktree**：评审或门禁失败时，优先在同一个 `fix/<票>` 分支与最近使用的 worktree 上继续修复，不重复新建分支/worktree 或重做前置步骤。
- **整批结束统一清理**：不要每票结束就删 worktree/target；整批 Wave 完成后统一 `git worktree prune`、按需清理残留 worktree 与 `./scripts/target-usage.ps1`/`./scripts/clean-targets.ps1` 处理的生成目录。
- **跨 PR 巡检时段提前评估**：若本 Wave 的合入时间跨过 PR 巡检（自动合并/rebase）时段，协调者需提前评估自动合并对当前分支 rebase 与合入批次的影响；必要时顺延本批合入或暂停自动合并，待批次状态明确后再恢复，避免自动 rebase 造成冲突或重复全量门禁。

## 6. 长任务阻塞与 CLI 投递

- **长任务阻塞协议**：worker 发起长测试、全量门禁、截图或其他长任务必须使用 `scripts/run-blocking.ps1`（或单次 shell 足够大 timeout）在同一进程内轮询等待到子进程 exit code；脚本把 stdout/stderr 写入 `-LogPath`、退出码写入 `-ExitCodePath`（两者可选），并支持 `-TimeoutSeconds` 超时终止进程树并非零退出（退出码 124）。**禁止在后台进程未结束时以「等待测试完成」之类的说明结束回合**；未发 `worker_done` 而 idle 时，协调者用 `orca orchestration send` 续推/检查。
- **`run-blocking.ps1` 用法**：支持 `-FilePath <可执行/脚本> -Arguments @(...)`（`.ps1` 直接传脚本路径会自动用当前 `pwsh -NoProfile -File` 调用，参数逐项传递）或 `-Command '<PowerShell 片段>'`；自身退出码等于子进程退出码。示例：

```powershell
./scripts/run-blocking.ps1 -LogPath .scratch/check-windows.log -ExitCodePath .scratch/check-windows.code -FilePath pwsh -Arguments @('-NoProfile','-File','./scripts/check-windows.ps1')
./scripts/run-blocking.ps1 -LogPath .scratch/capture-ui.log -ExitCodePath .scratch/capture-ui.code -FilePath ./scripts/capture-ui.ps1 -Arguments @('-Seeded')
./scripts/run-blocking.ps1 -SelfTest
```

- **长中文 CLI 参数**：多行或长中文的 `orchestration send/reply --body`、`worker_done`、issue comment、bot reply 先写入临时文件，再用 `--body-file <path>` / `--text-file <path>` 传递，避免 portable shell scanner 报 `invalid-structure`；`--subject` 保持简短。
