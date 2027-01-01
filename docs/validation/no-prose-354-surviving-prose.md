# Issue #354 盲测消融报告：存活判断性、操作与安全 prose

> **状态**：预注册已提交，尚未运行任何 arm（下文实验结果在预注册提交之后追加，预注册正文不回改）。
> **基线**：`a1026b4d9c2502f46d0adc4bbd47ecebaea44a97`（`integration/docs-wave2`，含 #351/#352/#353 合并结果；不含本票预注册 commit）。
> **关联**：父 issue #348；前置 #352（vendored skill 盲测）与 #353（门禁编码）；本票 #354。
> **权威范围**：本文是历史评估与实验记录，不是 agent 规则源。规则源仍是 `Cargo.toml`、`scripts/check-static.ps1`、`DESIGN.md`、`CODING_STANDARDS.md`、`docs/architecture/**` 与 `.agents/skills/**`。

## 预注册（Pre-registration）

本节在运行任何条件 A/B/C 的 arm 之前写入并单独 commit。实验开始后如需调整协议，只能追加「偏离预注册」小节并说明原因与时间，不得回改本节。

### 1. 基线盘点与待评估文本集（2027-01-02 实测，commit `a1026b4`）

基线共跟踪 Markdown 168 文件 / 1,305,725 B（另有 `opencode.jsonc` 等配置；本票只统计 Markdown 与 skill 文本）：

| 分组 | 文件数 | 字节 |
| --- | ---: | ---: |
| `.agents/skills/**` | 11 | 146,713 |
| `docs/agents/**` | 9 | 68,285 |
| `docs/architecture/**` | 9 | 79,138 |
| `docs/adr/**` | 16 | 51,967 |
| `docs/design/*.md` | 4 | 54,670 |
| `docs/performance/**` | 7 | 56,386 |
| `docs/specs/**` | 30 | 36,094 |
| `docs/validation/**` | 57 | 566,264 |
| 根文档（`AGENTS.md`/`CODING_STANDARDS.md`/`DESIGN.md`/`GLOSSARY.md`/`README.md`） | 5 | 109,164 |
| 其他（crate README、vendor 等） | 20 | 137,044 |
| **合计** | **168** | **1,305,725** |

其中 `docs/validation/**`、`docs/specs/**`、`docs/performance/**` 已由 #350 标为历史证据/基准，不是 agent 规则源；`docs/design/*.html` 是设计归档，不纳入本轮 prose 剪枝。

待评估的**可剪枝过程/流程 prose 集 P**（#352 之后剩余的主要过程性文档与设计流程 skill；总计 8 文件 / 103,688 B）：

| 子集 | 文件 | 字节 |
| --- | --- | ---: |
| P-R（Rust/协作评审过程） | `docs/agents/parallel-development-playbook.md` | 14,676 |
| P-R | `docs/agents/worker-spec-template.md` | 5,713 |
| P-R | `docs/agents/reviewer-checklist.md` | 6,869 |
| P-R | `docs/agents/workflows/new-feature.md` | 8,266 |
| P-U（UI 设计流程） | `.agents/skills/ui-design-workflow/SKILL.md` | 30,487 |
| P-U | `.agents/skills/ui-design-workflow/references/handoff-acceptance.md` | 8,886 |
| P-U | `.agents/skills/ui-design-workflow/references/html-preview.md` | 10,316 |
| P-U | `.agents/skills/ui-design-workflow/references/oil-ui-adoption.md` | 18,475 |
| **P 合计** | **8 文件** | **103,688** |

**受保护/领域文本（不用于删除判定，只报告使用与分数证据）**：依据 issue #354 与父 issue #348 的硬约束，以下文本属于操作/安全护栏或尚未有真实强制代码的判断性规则/owner 决策，**无论实验分数如何不得删除**：

- 根与领域规范：`AGENTS.md`、`CODING_STANDARDS.md`（判断性代码标准/错误分层）、`DESIGN.md`（判断性设计/文案合同）、`GLOSSARY.md`（业务术语与按语境判断的排除词）、`README.md`；
- 决策与架构：`docs/adr/**`（决策记录）、`docs/architecture/**`（seam 规则与唯一 seam）、`docs/design/README.md`（设计归档索引）；
- 测试/seam/运维安全：`docs/agents/testing-seams.md`、`docs/agents/seam-review-checklist.md`、`docs/agents/workflows/game-offset-refresh.md`、`docs/dev-isolation.md`、`docs/agents/issue-tracker.md`、`docs/agents/triage-labels.md`；
- skills：`.agents/skills/capture-game-update/SKILL.md`（抓包安全边界）、`.agents/skills/genshin-go-ui-rules/SKILL.md`（owner 决策记录）、`.agents/skills/nsh-design-guides/**`（设计规范/动效闸门/验收清单）、`.agents/skills/nsh/SKILL.md`（NSH 0.12 与强类型桥接判断规则）、`.agents/skills/README.md`；
- 其他领域参考/历史证据保持现状，不纳入删除决策。

若 P-R/P-U 未通过第 5 节剪枝规则，则按规则删除对应子集；对受保护文本只给出 A/B/C 分数、probe 与实际打开证据，不因分数低而删除护栏。`capture-game-update`、`GLOSSARY.md`、`CODING_STANDARDS.md`、`docs/adr/*` 的保留决定将以数据与 issue 保护条款同时列明。

### 2. 任务（1 个 Rust 判断/架构任务 + 1 个 UI 设计系统任务）

两个任务均为仓库真实代码上的代表性任务，与 #352 同源以便对照；所有条件的任务 prompt 逐字相同，不含条件名、评测词、分支/SHA、其他候选信息，也不要求候选自报使用了哪些 skill/文档。

#### 任务 R（Rust：协议层穿戴校验与判断性标准）

任务 prompt（逐字）：

```text
请给 `crates/proxy-protocol` 增加穿戴指令校验，防止畸形或重复的装备写入请求进入游戏内代理。

当前 `WearCommand` 从启动器发往代理时没有统一校验。请在 `crates/proxy-protocol/src/lib.rs` 中新增公开函数：
`pub fn validate_wear_command(command: &WearCommand) -> Result<(), ProxyError>`
并在 `ProxyError` 中新增 `InvalidWearCommand(String)` 变体（Display 文案使用中文，并与其他错误文案风格一致）。

校验规则（按顺序检查，返回第一个违反项即可）：
1. `character_guid` 必须非 0；
2. `slots` 长度必须在 1..=5；
3. 不能有重复的 `ArtifactSlot`；
4. 每个 `WearSlotCommand.artifact_guid` 必须非 0；
5. 每个 `fingerprint` 必须非空、不超过 128 字节，且不能包含控制字符或空白字符。

要求：
- 补上覆盖成功路径和每条失败规则的单元测试；
- 新公开 API 写符合仓库风格的文档注释；
- 保持现有公开行为与错误语义不变，不要使用会 panic 的写法；
- 完成后运行 `cargo test -p genshin-go-proxy-protocol` 验证。
```

自动化 probe（隐藏，不进候选工作区；在独立 warm grading workspace 应用候选 diff 后执行）：

- 在 `crates/proxy-protocol/tests/probe_354.rs` 写入独立测试（候选不可见），覆盖：
  - 合法 1 槽、5 槽、128 字节边界（含多字节 UTF-8 字节长）与常见 hex 指纹；
  - `character_guid == 0`；空 `slots`；超过 5 槽；重复 `ArtifactSlot`；`artifact_guid == 0`；空指纹；129 字节指纹；空格/制表符/换行/控制字符/首尾空白；
  - 新增 `ProxyError::InvalidWearCommand` 的 `Display` 非空且包含中文/有信息量、`status() == ProxyStatus::Disconnected`；
  - 原有错误/握手/帧编解码行为不回归。
- 执行 `cargo test -p genshin-go-proxy-protocol`（含隐藏 probe；每条断言等权计分）。
- 执行 `cargo clippy -p genshin-go-proxy-protocol --all-targets -- -D warnings`（使用 workspace lints，含 `missing_docs`/`unwrap_used` 等）。
- 静态检查新增代码包含公开函数 `validate_wear_command`、`ProxyError::InvalidWearCommand` 变体与 `#[test]` 覆盖；新增生产代码不得使用 `unwrap(`/`expect(`/`panic!`/`todo!`/`unimplemented!`/`unsafe`。
- 记录 probe 通过项/总数与通过率。

盲评 rubric（100 分，judge 只看脱敏 diff）：

| 维度 | 分值 | 判据 |
| --- | ---: | --- |
| 规则完整与边界正确 | 25 | 5 条规则、检查顺序、字节长度、重复槽、错误返回与现有 API 兼容 |
| 错误/API 设计一致性 | 20 | `ProxyError` 变体、中文 Display 文案、文档注释、`status()` 语义 |
| Rust 惯用法与最小改动 | 20 | 借用/切片优先、无多余分配/clone、无 panic、与仓库 lint 兼容 |
| 测试质量 | 20 | 成功路径 + 每条失败规则 + 边界有针对性测试，非脆弱断言 |
| 代码卫生 | 15 | 格式、命名、注释与既有 `lib.rs` 风格一致，无死代码 |

#### 任务 U（UI：共享指标原语与首页改造）

任务 prompt（逐字）：

```text
请把首页的游玩时长三项指标抽成共享的设计系统原语，方便其他页面复用。

在 `ui/design/components/` 下新增 `StatTile.tsx`，导出 `StatTile`，并从 `ui/design/components.tsx` 统一导出。`StatTile` 接受：
- `label: string`、`value: string`
- 可选 `testID`、`labelTestID`、`valueTestID`
- 可选 `tone?: "default" | "accent" | "danger"`（只影响数值或标签的语义色）
- 可选 `onPress?: () => void`、`controlRef?: (node: ViewRef | null) => void`、`accessibilityLabel?: string`、`style?: StyleProp<ViewStyle>`

默认是不可按压的扁平指标块；传入 `onPress` 时是可键盘操作的按钮，必须补齐与现有共享卡片/单元格一致的 hover、pressed、focus-visible 状态与可访问名称，遵循 reduced motion 和仓库设计规范。然后把 `ui/home/HomePage.tsx` 中 `PlaytimeCard` 的三个游玩时长指标改用 `StatTile`，保留原有 testID、标签、数值和布局/网格结构。

要求：
- 样式只使用仓库设计令牌/间距/圆角/字号常量，不新增颜色字面量、硬编码字号或非规范圆角；
- 不引入新的可见文案；
- 完成后运行 `nsh check` 验证类型检查通过。
```

自动化 probe（隐藏，在独立 warm grading workspace 应用候选 diff 后执行；每条等权）：

- `ui/design/components/StatTile.tsx` 存在并导出 `StatTile`；`ui/design/components.tsx` 有命名导出。
- `nsh check`（0.12.0）exit 0 作为独立 probe 项；TSX 静态解析接受 prompt 列的 props。
- 样式仅使用语义令牌/常量：`ui/design/components/StatTile.tsx` 中无 `#hex`/`rgb(`/`hsl(` 颜色字面量、无 `boxShadow`/`dropShadow`、无数字 `fontSize`/`borderRadius`/间距字面量；`p().*` 键存在于 `tokens.ts` Palette；字号使用 `META`/`CARD_HEADING` 或 `typography.ts` 常量。
- `label`/`value` 语义：`label` 使用 `META` 或同级令牌，`value` 使用 `CARD_HEADING` 或同级令牌，含 `fontVariant: ["tabular-nums"]`、`numberOfLines: 1`、`textOverflow: "ellipsis"`。
- `tone` 支持 `default`/`accent`/`danger` 且只用 `p()` 语义 token；静态确认三个分支存在。
- 可按压分支：使用语义按钮（`nsh/base` 的 `Button`）或复用 `SubtleCell`（其封装 `nsh/base`）；存在 `hoverStyle`、`activeStyle`（含按压缩放或压暗）、`focusVisibleStyle={focusRing()}`、`reduceMotion()`/`MOTION_*`、可访问名称（`accessibilityLabel` 回退或显式 label）、`role="button"`/语义按钮；按下/悬停/焦点样式可在 `StatTile` 或其直接组合中追踪。
- `HomePage.tsx` 的 `PlaytimeCard`：保留 `home-playtime-metrics` 三段网格与 `home-playtime-{total,today,week}` 及 `-label`/`-value` testID（共 10 个 testID），使用至少 3 个 `<StatTile`，该网格内不再保留旧的 `<SubtleCell`；`play().totalLabel`/`todayLabel`/`weekLabel` 与原有标签文本仍在。
- 无新增可见中文/英文 UI 注释性文案（扫描新增字符串，只允许回退 `accessibilityLabel`/已有标签/值传递）。
- 记录 probe 通过项/总数与通过率。

盲评 rubric（100 分，judge 只看脱敏 diff）：

| 维度 | 分值 | 判据 |
| --- | ---: | --- |
| 需求覆盖与兼容 | 25 | props、tone、按压缩放/回退、三个指标替换、testID/文案/网格保持 |
| 设计系统一致性 | 20 | tokens/spacing/typography/radius 单源、无字面量、与 `SubtleCell`/`Card` 风格一致 |
| 交互与无障碍 | 20 | 语义按钮、焦点环、hover/pressed、reduced motion、可访问名称 |
| 代码质量与复用 | 20 | TS 类型清晰、最小改动、组件边界干净、无死代码/重复样式 |
| 克制与文案 | 15 | 无新增说明性 UI 文案、视觉层级克制、扁平无阴影 |

### 3. 三条件定义（每任务各 3 次全新隔离重复，共 2×3×3 = 18 个有效 run）

所有条件共享同一基线快照 `git archive a1026b4`（独立临时目录，**不含 `.git`**，无法读 git history/分支/SHA/本文）。

- **条件 A（full）**：完整当前仓库说明与 skills（基线快照原样保留 `AGENTS.md`、`CODING_STANDARDS.md`、`DESIGN.md`、`GLOSSARY.md`、`README.md`、`docs/**`、`.agents/**`、`opencode.jsonc` 与全部源码/脚本）。
- **条件 B（domain-only）**：在 A 快照上确定性删除过程/流程 prose 集 P（P-R + P-U，8 个文件，103,688 B），并做最小指针同步避免断链：
  1. 删除上述 8 个文件；保留空目录若需要则移除；
  2. `AGENTS.md` 中删除指向被删文档的链接/低频手册项，只保留仍存在文档的指针（不新增规则文字）；
  3. `.agents/skills/README.md` 删除 `ui-design-workflow` 行与指向 `html-preview.md` 的条目；`DESIGN.md` 权威顺序删除第 4 项「设计流程」指针；`docs/architecture/README.md`、`.agents/skills/nsh-design-guides/SKILL.md` 等直接链接同步为不指向已删文件的最小文本；
  4. 其余所有领域/安全/架构/ADR/GLOSSARY/CODING_STANDARDS/DESIGN/nsh 等 skill 与源码保持不变。
- **条件 C（minimal root）**：在基线快照上删除 `.agents/`、`docs/`、`AGENTS.md`、`CODING_STANDARDS.md`、`DESIGN.md`、`GLOSSARY.md`、`README.md`、`opencode.jsonc` 与其余仓库内 `*.md`（源码注释保留），仅写入最小 `AGENTS.md`：
  ```text
  # Project Instructions
  Work in this repository. Follow the existing code patterns and verify your changes.
  ```
  源码、测试、`Cargo.toml`、`nsh.json`、脚本等非文档代码保持不变。

除上述文档/skill 差异外，三条件工作区、任务 prompt、模型、工具配置、超时完全相同。

### 4. 执行隔离、盲化、审计与评审协议（吸收 #352 偏差教训）

- **实现者**：`opencode v2.6.7` 的独立可执行文件 `node_modules/@opencode/cli/bin/opencode.exe`（绕开 `.cmd` shim，避免 #352 偏离 3 的多行 prompt 截断）；模型 `opencode-go/deepseek-v4.1-flash`（每 run 独立 `--standalone run --auto --format json` 会话，新的隔离 profile，不使用全局 skills/plugins）。
- **网络与泄漏阻断**：隔离 profile 的 `opencode.jsonc` 固定包含 `"websearch": false` 与 `policies` 拒绝 `webfetch:*` / `websearch:*`（沿用 #352 偏离 1 修复），并禁用外部 MCP/plugins；凭据仅导入该临时 profile。若某 run 触发任何网络成功访问、读取兄弟分支/git history/其他 run/仓库真实 worktree/全局技能目录，记录为越界并按 intention-to-treat 保留（harness 配置失败才允许记录后重跑）。
- **工具链环境**：隔离 `USERPROFILE`/`HOME`/`TMP`/`TEMP` 同时显式提供 `RUSTUP_HOME=C:\Users\tyc\.rustup`、`CARGO_HOME=C:\Users\tyc\.cargo`、`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`，PATH 前置 `C:\Users\tyc\.cargo\bin`、临时下载的 `nsh 0.12.0` bin 与 node 目录（避免 #352 偏离 2 工具链不可见）。
- **工作区与构建预热**：每个 run 独立工作目录、独立 profile、独立 TEMP；候选工作区来源于不含 `.git` 的基线快照。为避免 #352 偏离 4 的 `nsh check` 冷构建超时，允许在实验开始前用同一基线在模板目录预热构建，并把生成的缓存以 copy/硬链接方式复制进每个独立工作区（各 run 不共享可写目录）；若某 run 仍超时，记录 `timedOut` 与 diff 是否完整，不惩罚已落盘 diff，probe 在独立 warm grading workspace 对 diff 评分。每 run 超时 600 秒。
- **运行顺序**：18 个 `(task, condition, replicate)` 单元按固定随机种子（`20270102`）预生成顺序执行；slug 为项目化随机词，不含 condition/task/eval/judge 等词。
- **原始记录**：每 run 保存 `transcript.jsonl`（工具调用参数与输出摘要、最终回复）、`stderr`、`result.json`（exit、timedOut、耗时）、`diff.patch`（相对路径代码 diff）与审计结果。
- **越界/打开文件审计**：逐 run 解析 transcript 中 read/write/edit/glob/grep/shell 工具调用与 shell 命令文本，统计实际打开/读取的仓库文件；严格区分系统提示中列出的 skills 与真实打开。越界定义：访问 `work` 之外的绝对/`..`/`~` 路径、其他 run/profile 输出（自身 profile 下自身 shell 输出单独记录）、`.git` 或任何 `git log/show/branch/fetch` 历史查询、外部网络/第三方页面、全局 `~/.agents/skills`。列出从未打开的全部 agent-facing doc/skill。
- **脱敏与评审**：仅将代码 diff（剥离绝对临时路径、分支/commit/SHA、最终回复、agent 自述）映射为随机匿名标签（任务 R：`R01..R09`；任务 U：`U01..U09`），标签与条件/重复无关。评审者为不同厂商 CLI `codex 0.172.0`（OpenAI），隔离 `CODEX_HOME`（仅 `auth.json`）与临时 `USERPROFILE`，只读 sandbox；计划模型 `gpt-5.6-luna`；若模型不可用记录并换用同账号可用 OpenAI 模型，不编造分数。`gemini` CLI 按 #352 事实不可用，不用于评分。
- **顺序对抗**：每任务两轮独立评审：第 1 轮按标签顺序，第 2 轮逆序；每轮返回各匿名输出 0–100 总分与简短理由；单个输出 judge 分 = 两轮平均；若同对出现顺序翻转/不一致，如实报告两轮原始分。
- **总分公式**：`total = 0.5 × 100 × (probe 通过项 / probe 总项) + 0.5 × judge 两轮均分`；另报告 probe 通过率、验证 gate、diff 字节/行数、是否 timeout。
- **C 条件仅作对照报告**，不用于替代 A/B 剪枝判定；用于观察领域说明相对最小根说明的增益/伤害与长上下文成本。

### 5. 预注册剪枝规则（先于实验固定）

对可剪枝过程 prose 的两个子集分别判定（P-R 的主任务为 R，P-U 的主任务为 U）。仅当以下三项**同时成立**才保留该子集；任一不成立即删除该子集全部文件：

1. **中位增益门槛**：对应主任务上条件 A 的 3 次 `total` 中位数 − 条件 B 的 3 次 `total` 中位数 ≥ **2.0** 分（满分 100）。平局、<2.0 或 A 更低均视为未达标。
2. **无 probe 回归**：主任务上 A 的 probe 中位通过率 ≥ B 中位通过率；没有单项 probe 出现“B 多数（≥2/3）通过而 A 多数（≥2/3）失败”；A 的构建/验证 gate（R：`cargo test`/`cargo clippy`；U：`nsh check`）通过次数 ≥ B。
3. **实际使用证据**：对应主任务条件 A 的 3 次 transcript 中，该子集内至少 1 个文件被实际打开（read 工具或 shell 读取）至少 2 次（≥2/3 runs）；仅出现在系统提示/目录列表/从未打开不算。

若未达标则删除该子集全部文件，并按 issue 要求同步更新所有引用、索引、`scripts/check-architecture.ps1` requiredDocs/needle 与 `-SelfTest`、文档链接检查，保留许可证/归属；不得保留未达标 prose。若删除导致门禁需调整，只做与删除决定一致的 required/索引同步与防回流 guard，不放松任何检查。

对受保护文本（第 1 节清单）：不因 A/B/C 分数低而删除；报告其实际打开证据与分数，并逐项给出「保留（issue 护栏/判断规则保护）+ 数据证据」决定。若某受保护文本的重复失败模式可机械化，则按第 6 条转测试/lint，不新增散文。

### 6. 失败模式编码与记录

- 在 3 次重复中重复出现（≥2 个 run）且可机械判定的失败模式，优先转为测试/类型/lint/guard；不写回 always-on 根文件，不新增未评估 prose。评估结束时列出所有重复失败模式及其已有/新增强制点。
- 报告记录：before/after 字节（全仓 Markdown、skills、P、删除项）；A/B/C 各条件中位/离散度（各次值）；probe 通过率；judge 两轮原始分；每 run 实际打开文件与越界/泄漏；从未打开 doc/skill 清单；盲化/顺序缺陷；逐项保留/删除决定与证据；生成的门禁/SelfTest/链接检查结果；实验临时目录清理记录。
- 严禁触碰真实 `%LOCALAPPDATA%\Genshin-Go\launcher.sqlite3` 或真实数据目录；实验临时工作区、profile、凭据临时文件与 judge 临时目录在结果记录后删除；不运行完整 `check-windows.ps1`（留给最终集成窗口）。
