# 并行开发手册（协调者 / worker 共同遵守）

本手册固化 2026-12-27 复盘形成的并行节奏与门禁纪律。目标是让多条 UI 页面票同时推进时不抢共享文件、不重复跑全量门禁、不把 UI/UX 评审拖到队列末尾；与 `AGENTS.md`、`DESIGN.md`、`scripts/check-static.ps1` 冲突时，以这些既有规范为准。

## 1. 前置票与 3 lane

- **先做前置票，再铺页面票**：共享原语（`ui/design/`）、顶栏通知中心（`ui/shell/`）与数据资产基础设施（`crates/genshin-data-gen`、共享资产、桥接契约）先拆成独立前置票；它们决定后续页面的公共接口与视觉基线。
- **页面票按文件边界并行**：前置接口定稿后，页面票按 `ui/<page>/`、桥接模块与独立测试文件的边界铺成 3–4 条并行 lane（例如 3–4 个 worker 同时做不同页面），不同 lane 不修改同一页面目录或同一共享文件。
- **页面票模板固定要求**：
  - 只动本页目录（`ui/<page>/`、对应桥接文件与只读共享原语）及其独立测试文件；
  - 写清独立测试文件路径（`tests/.fixture/tsx-<page>-*.test.tsx`、`tests/.fixture/.windows/tsx-<page>-*.test.tsx`），不得要求在 `App.test.tsx` 尾部追加；
  - 写清依赖的前置票与允许复用的共享原语/资产，禁止顺手改 `ui/design/`、`assets/`、`crates/genshin-data-gen` 等共享范围。
- **不要等前置全部合并才准备**：前置票还在 review/合入时，页面票的 spec、Issue、分支与 worktree 就可以先准备好；只有最终 rebase/合入依赖前置 commit，避免空等。

## 2. 共享资产与冲突纪律

- **生成物只能由生成流程/脚本产生**：`assets/encyclopedia-v3.json`、`assets/encyclopedia-v3.json.deflate`、`assets/game-data-v2.json`、`assets/game-data-v2.json.deflate`、`assets/official-icon-overrides.json` 只能由 `genshin-data-gen build/pack`、`scripts/refresh-official-icon-overrides.mjs` 与 `scripts/update-game-data.ps1` 等既有生成/发布流程产出或更新。**任何 UI 票未获授权不得直接手改这些文件、`crates/genshin-data-gen` 或 `crates/genshin-data/` 共享资产**；需要修正数据、字段或图标映射时，单独开前置/数据票并走生成与校验链路。
- **共享资产集中在前置数据票一次完成**：图标映射、百科资产与官方 override 的增删改集中到同一数据票处理，页面票只消费，不并行触碰同一 JSON/deflate。
- **每个页面新增独立测试文件**：优先新增 `tests/.fixture/tsx-<page>-*.test.tsx`（真实 Windows 交互放 `tests/.fixture/.windows/tsx-<page>-*.test.tsx`），不要都堆进巨型 `App.test.tsx`；`App.test.tsx` 只保留必要的最小改动，降低并行 rebase 冲突。
- **自动门禁兜底**：`scripts/check-static.ps1` 会自动运行 `scripts/verify-generated-assets.mjs`，校验 `encyclopedia-v3.json` 与 `.deflate` 逐字节解压一致及末尾 checksum、`official-icon-overrides.json` 仅使用官方信任主机 HTTPS 图片，以及圣遗物 `twoPieceEffect` 与成就 `commission` 字段约束；不要绕过或手改校验脚本/资产来“修绿”。

## 3. 门禁与 Wave 节奏

- **开发期按票分级快检**（worker 在分支内完成）：
  - 通用：`./scripts/check-static.ps1`、`./scripts/capture-ui.ps1 -Seeded`（改 UI 时）；
  - 触及 Rust/桥接：`./scripts/check-windows.ps1 -Fast`（Clippy + `cargo test --lib`）与受影响的夹具测试；
  - 纯文档/脚本：`./scripts/check-static.ps1` + 对应脚本 `-SelfTest`；
  - 纯 `ui/` TS/TSX：`./scripts/check-windows.ps1 -OnlyNsh` 或 `./scripts/check-windows.ps1 -Changed` 跑本页 NSH 检查/测试，避免无关全量 Rust 阶段。
- **同一 Wave 的 2–4 票串行合入**：每票在独立分支/开发 worktree 完成并通过自身快检与 UI/UX 评审后，按依赖顺序串行 rebase 合入；不要每票合入后各自跑一次全量门禁再反复 rebase 重跑。
- **唯一集成窗口跑一次全量**：同一 Wave 全部串行合入后，由协调者指定的唯一集成窗口在最新 `main` 上独占运行一次完整 `./scripts/check-windows.ps1`（全量串行，不与其他构建/worker 抢占）。失败时回退给对应票修复，只让受影响的票与集成窗口补跑，不把全量负担摊给每票。
- **全量必须等结果再收尾**：集成窗口发起的 `check-windows.ps1` 必须等退出码与阶段耗时汇总出来后再 `worker_done`/汇报；不要在长跑检查仍在进行时提前结束 worker。
- **现有开关**：`-Fast`（仅 Clippy + 单元测试）、`-Changed`（按改动面分级，`-PlanOnly` 预览、`-BaseRef` 指定基线）、`-OnlyNsh`、`-ParallelNsh`（根项目与隔离夹具 NSH 阶段用独立子进程并行，保持各自独立 `target/`）、`-Filter`（只跑根项目 `nsh test`）、`-SelfTest`（范围分类离线用例）。`-ParallelNsh` 的实际默认行为与后续新增开关以 `./scripts/check-windows.ps1` 脚本帮助及 `README.md` 为准。

## 4. UI/UX 评审流水线

- **分支完成即送审**：worker 完成实现、自检与真实截图后立刻向 UI/UX 负责人发送评审请求，不必等合并进 `main`；评审可与集成窗口并行。
- **评审请求模板固定包含**：Issue 编号/链接、commit SHA、截图目录（`./scripts/capture-ui.ps1 -Seeded` 的浅/深双主题 1920×1280 截图）、门禁摘要（`check-static`、受影响 `-Fast`/`.windows`/夹具测试、脚本自测的实际结果）。
- **硬阻断（必须修后才能合入）**：违反全站硬规则（`DESIGN.md`/共享原语/颜色单源/字号/间距/圆角/伪图标/文案红线）、对比度不达标、有图必显未满足、内容遮挡/截断、数据契约或交互语义错误。发现问题直接回退给该票 worker 修复。双主题对比断言可复用 `tests/.fixture/tsx-primitives-wave1.test.tsx` 的 `channelLuminance`/`contrastRatio`/`resolvedColor` 辅助与 `tests/.fixture/.windows/tsx-encyclopedia-redesign.test.tsx` 的深浅主题切换断言模式，不引入新依赖。
- **非阻塞建议进统一 polish 池**：不影响硬规则与数据契约的视觉润色建议统一记录到 polish 池，由后续批量票集中处理，避免阻塞当前 Wave。
- **评审额度不可用时**：协调者先完成自动化门禁与截图抽检，并在队列/交接记录中明确标注「待补审」及已抽检范围；额度恢复后优先补审，不要把补审拖到队列末段或直接跳过。

## 5. 队列与 worker 生命周期

- **队列状态机**：`ready → working → review → full-gate → merged`。只有当前状态对应的动作完成才推进；`full-gate` 仅在唯一集成窗口对整 Wave 执行，单票不占用。
- **Stall watchdog**：worker 超过 10 分钟无进度更新（`task-update`/会话活动）时先 `worker-read` 确认其是否仍在有效执行或等待外部；确认卡死/无响应则 `worker-stop` 后重开该票（复用原分支/最新 worktree），不要干等 30 分钟或让整个 Wave 停摆。
- **修复复用既有分支与 worktree**：评审或门禁失败时，优先在同一个 `fix/<票>` 分支与最近使用的 worktree 上继续修复，不重复新建分支/worktree 或重做前置步骤。
- **整批结束统一清理**：不要每票结束就删 worktree/target；整批 Wave 完成后统一 `git worktree prune`、按需清理残留 worktree 与 `./scripts/target-usage.ps1`/`./scripts/clean-targets.ps1` 处理的生成目录。
- **跨 PR 巡检时段提前评估**：若本 Wave 的合入时间跨过 PR 巡检（自动合并/rebase）时段，协调者需提前评估自动合并对当前分支 rebase 与合入批次的影响；必要时顺延本批合入或暂停自动合并，待批次状态明确后再恢复，避免自动 rebase 造成冲突或重复全量门禁。
