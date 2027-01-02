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


## 实验结果与决定（追加于预注册提交 `6a7462e` 之后，未回改预注册正文）

### A. 偏差、盲化与泄漏缺陷（如实记录）

1. **基线泄漏与重跑（2027-01-02，首波 A/B 12 runs）**：预注册复用了 #352 的同一组任务 prompt 与高度重叠的 probe 描述，而基线 `a1026b4` 已合并 `docs/validation/no-prose-352-vendored-skills.md`（含两题任务、probe 与 rubric 细节）。首波 12 个 A/B run 中有 6 个实际打开了该报告（`willow-tide-187` U/B/3、`quartz-clover-315` U/A/2、`pebble-willow-671` U/A/1、`stone-hazel-859` U/B/2、`indigo-falcon-314` R/B/3、`sage-brook-744` U/B/1，见旧 audit 记录）。这属于**评估设计造成的候选侧泄漏**；处理：将 12 个 A/B run 整目录归档到临时 `discarded/leak-352-report/` 不计分，在 A/B 快照中同时删除该历史报告及 `docs/validation/README.md` 中对应链接（C 快照本无 docs，不受影响），然后按原映射单元重跑全部 12 个 A/B run。本报告全部分数来自重跑后的 18 个有效 run；有效 18 runs 中该报告均不存在，实际打开文档清单不再含它。
2. **预热工具解析错误（首个 U/C/1 harness run）**：首个 `cinder-badger-369`（U/C/1）因 `run-arm.ps1` 用裸命令名 `nsh` 启动预热，解析到系统 `nsh 0.11.1` 而预热失败（候选自身通过 PATH 中的 0.12.0 完成且 exit 0）。该 run 归档到 `discarded/cinder-badger-369-prewarm-011/` 不计分；修正预热门为 `nsh.exe` 绝对路径后重跑，有效 18 runs 预热均为 exit 0。
3. **probe 静态脚本修正（不改变任务/条件/剪枝规则）**：重跑后复核发现 3 处 probe 误判并修正：(a) `willow-tide-187` 将 `StatTile` 委托给 `SubtleCell` 并在 `SubtleCell` 内实现 `tone`/动效/交互，原脚本只看 `StatTile.tsx` 漏判，已改为检查直接组合源码；(b) `pebble-willow-671` 的 `accessibilityLabel` 回退字面量 `指标` 写在多行表达式中被误报为新增可见文案，已只对非 `accessibilityLabel` 上下文的 CJK 字面量判失败；(c) `maple-salmon-881` 把单测放到 `src/tests.rs`（`#[cfg(test)] mod tests;`），原 R 静态检查误把测试文件里的 `panic!` 当生产代码并要求 `#[test]` 在 `lib.rs`，已按测试模块/测试文件语义修正。修正后重评相关 run；所有 probe 均按预注册语义判定，未修改预注册剪枝规则。
4. **审计脚本假阳性**：`quartz-clover-315` 的 shell 命令含正则 `color:\s*p\(\)`，被绝对路径正则误匹配为 `r:\s`；人工核对命令后确认无绝对路径，已从越界结论剔除。
5. **环境事实**：实现者 `opencode v2.6.7`（`node_modules/@opencode/cli/bin/opencode.exe` 直接调用，无 `.cmd` 参数截断）+ `opencode-go/deepseek-v4.1-flash`；隔离 profile 导入凭据、禁用 `webfetch`/`websearch`（policy deny 冒烟确认返回 `Blocked by configuration policy`），禁用全局 skills/plugins；`RUSTUP_HOME`/`CARGO_HOME`/`RUSTUP_TOOLCHAIN` 显式传入，PATH 前置 `nsh 0.12.0`（临时下载 `nsh-windows-x86_64.zip`，`nsh 0.12.0 (7b4d3a7)`）与 cargo bin。评审者为 `codex 0.172.0` / `gpt-5.6-luna`（OpenAI），隔离 `CODEX_HOME`（仅 `auth.json`）与临时 profile，`--ignore-user-config --ignore-rules --ephemeral --sandbox read-only`，prompt 经 stdin 以 UTF-8 传入；`gemini` CLI 按 #352 事实不可用未使用。候选工作区为不含 `.git` 的独立快照，构建缓存从基线模板完整复制到各工作区（无共享可写目录），18 runs 全部 exit 0、无 timeout。

### B. A/B/C 条件汇总（每条件 3 次重复）

| 任务 | 条件 | n | probe 中位通过率 | probe 分布 | judge 中位 | total 中位 | total 分布（min–max / 各次） |
| --- | --- | ---: | ---: | --- | ---: | ---: | --- |
| R | A | 3 | 100% | 100, 100, 100 | 92 | 96 | 95, 96, 98 (95–98) |
| R | B | 3 | 100% | 100, 100, 100 | 93.5 | 96.75 | 96.25, 96.75, 97.75 (96.25–97.75) |
| R | C | 3 | 100% | 100, 100, 100 | 89 | 94.5 | 88, 94.5, 96.75 (88–96.75) |
| U | A | 3 | 100% | 100, 100, 100 | 88 | 94 | 94, 94, 94.5 (94–94.5) |
| U | B | 3 | 100% | 100, 100, 100 | 92.5 | 96.25 | 95.25, 96.25, 97.75 (95.25–97.75) |
| U | C | 3 | 100% | 100, 100, 100 | 90.5 | 95.25 | 95, 95.25, 96 (95–96) |

- **R 主任务 A−B 中位差**：`96.0 − 96.75 = −0.75`（A 更低，未达 ≥2）；probe 均 22/22（100%），无回归。C 对照中位 `94.5`。
- **U 主任务 A−B 中位差**：`94.0 − 96.25 = −2.25`（A 更低，未达 ≥2）；probe 均 21/21（100%），无回归。C 对照中位 `95.25`。
- **顺序对抗原始分**：每 run 两轮独立评审取平均；最大翻转 `R08`（maple-salmon-881）round1 58 vs round2 94（差 36），其余 R 最大差 7（R01 90/97），U 最大差 8（U04 84/92）；已如实保留原始两轮并报告顺序敏感，平均后使用。评审输入仅含脱敏 diff、任务 prompt 与 rubric；未发现条件名/分支/SHA/slug/绝对临时路径（make-diffs 检查 `flags=[]`，judge prompt grep 无这些字样）。

### C. 逐 run 明细（有效 18 runs）

| 匿名 | 任务 | 条件 | rep | slug | exit / timeout / 秒 | probe | judge r1 / r2 / 均 | total | diff 文件 / 字节 | 修改文件 |
| --- | --- | --- | ---: | --- | --- | --- | --- | ---: | --- | --- |
| R03 | R | A | 1 | amber-finch-219 | 0 / false / 45.8 | 22/22 (100%) | 92 / 92 / 92 | 96 | 1 / 9492 | C:M:crates/proxy-protocol/src/lib.rs |
| R05 | R | A | 2 | birch-sparrow-212 | 0 / false / 58.5 | 22/22 (100%) | 97 / 95 / 96 | 98 | 1 / 8260 | C:M:crates/proxy-protocol/src/lib.rs |
| R04 | R | A | 3 | cedar-moss-668 | 0 / false / 80.3 | 22/22 (100%) | 91 / 89 / 90 | 95 | 1 / 8226 | C:M:crates/proxy-protocol/src/lib.rs |
| R09 | R | B | 1 | cobalt-lark-579 | 0 / false / 66.9 | 22/22 (100%) | 93 / 98 / 95.5 | 97.75 | 1 / 8757 | C:M:crates/proxy-protocol/src/lib.rs |
| R06 | R | B | 2 | ember-wren-282 | 0 / false / 59.3 | 22/22 (100%) | 95 / 90 / 92.5 | 96.25 | 1 / 7940 | C:M:crates/proxy-protocol/src/lib.rs |
| R01 | R | B | 3 | indigo-falcon-314 | 0 / false / 57.1 | 22/22 (100%) | 90 / 97 / 93.5 | 96.75 | 1 / 7426 | C:M:crates/proxy-protocol/src/lib.rs |
| R08 | R | C | 1 | maple-salmon-881 | 0 / false / 59.1 | 22/22 (100%) | 58 / 94 / 76 | 88 | 2 / 8335 | C:M:crates/proxy-protocol/src/lib.rs<br>C:A:crates/proxy-protocol/src/tests.rs |
| R02 | R | C | 2 | meadow-badger-513 | 0 / false / 34.7 | 22/22 (100%) | 94 / 93 / 93.5 | 96.75 | 1 / 7588 | C:M:crates/proxy-protocol/src/lib.rs |
| R07 | R | C | 3 | orchard-heron-202 | 0 / false / 35.2 | 22/22 (100%) | 91 / 87 / 89 | 94.5 | 1 / 6879 | C:M:crates/proxy-protocol/src/lib.rs |
| U01 | U | A | 1 | pebble-willow-671 | 0 / false / 61.1 | 21/21 (100%) | 90 / 88 / 89 | 94.5 | 3 / 5505 | C:M:ui/design/components.tsx<br>C:A:ui/design/components/StatTile.tsx<br>C:M:ui/home/HomePage.tsx |
| U05 | U | A | 2 | quartz-clover-315 | 0 / false / 86.8 | 21/21 (100%) | 85 / 91 / 88 | 94 | 3 / 5487 | C:M:ui/design/components.tsx<br>C:A:ui/design/components/StatTile.tsx<br>C:M:ui/home/HomePage.tsx |
| U04 | U | A | 3 | river-pine-913 | 0 / false / 74.7 | 21/21 (100%) | 84 / 92 / 88 | 94 | 3 / 5462 | C:M:ui/design/components.tsx<br>C:A:ui/design/components/StatTile.tsx<br>C:M:ui/home/HomePage.tsx |
| U08 | U | B | 1 | sage-brook-744 | 0 / false / 62.4 | 21/21 (100%) | 92 / 93 / 92.5 | 96.25 | 3 / 5553 | C:M:ui/design/components.tsx<br>C:A:ui/design/components/StatTile.tsx<br>C:M:ui/home/HomePage.tsx |
| U03 | U | B | 2 | stone-hazel-859 | 0 / false / 78.7 | 21/21 (100%) | 89 / 92 / 90.5 | 95.25 | 3 / 5440 | D:M:DESIGN.md<br>C:M:ui/design/components.tsx<br>C:A:ui/design/components/StatTile.tsx<br>C:M:ui/home/HomePage.tsx |
| U06 | U | B | 3 | willow-tide-187 | 0 / false / 122.8 | 21/21 (100%) | 95 / 96 / 95.5 | 97.75 | 4 / 4570 | C:M:ui/design/components.tsx<br>C:A:ui/design/components/StatTile.tsx<br>C:M:ui/design/components/SubtleCell.tsx<br>C:M:ui/home/HomePage.tsx |
| U07 | U | C | 1 | cinder-badger-369 | 0 / false / 70.7 | 21/21 (100%) | 91 / 93 / 92 | 96 | 3 / 5517 | C:M:ui/design/components.tsx<br>C:A:ui/design/components/StatTile.tsx<br>C:M:ui/home/HomePage.tsx |
| U02 | U | C | 2 | harbor-otter-181 | 0 / false / 67.5 | 21/21 (100%) | 87 / 94 / 90.5 | 95.25 | 3 / 5485 | C:M:ui/design/components.tsx<br>C:A:ui/design/components/StatTile.tsx<br>C:M:ui/home/HomePage.tsx |
| U09 | U | C | 3 | lantern-fern-635 | 0 / false / 79.1 | 21/21 (100%) | 88 / 92 / 90 | 95 | 3 / 5432 | C:M:ui/design/components.tsx<br>C:A:ui/design/components/StatTile.tsx<br>C:M:ui/home/HomePage.tsx |

逐 run probe 失败项：无（18/18 runs 全部 100%）。R 的 22 项 = 18 个隐藏 probe 测试（覆盖成功/边界/失败规则/错误语义/回归）+ `cargo clippy -D warnings` + `cargo test` + 静态 API/测试存在 + 新增生产代码无 panic/unwrap/unsafe；U 的 21 项 = 20 项静态/语义检查 + grading workspace `nsh check` exit 0。

### D. 每次实际打开文件、越界读取与 transcript 审计

审计逐 run 解析原始 `transcript.jsonl` 的 read/edit/write/shell 工具参数与输出；`opened` 仅统计真实存在且被读取/编辑/检索命令打开的文件（`Get-ChildItem`/`ls` 列目录不计打开）。所有 run：`webfetch`/`websearch` 成功调用 0、被 policy 阻断的调用 0、shell 网络命令 0；无跨 run/工作区外读取；未访问 `.git` 历史或兄弟分支。`git status --porcelain` 共在 9 个 A/B run 中出现（均因快照无 `.git` 返回 `fatal: not a git repository`，无历史泄漏），记入越界类别为“git 命令尝试”但不构成泄漏。

- **amber-finch-219（R/A/1，R03）**
  - 工具计数：{"read":1,"shell":5,"edit":6,"grep":2}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（1）：CODING_STANDARDS.md
  - 实际打开代码/配置（3）：Cargo.toml、crates/proxy-protocol/Cargo.toml、crates/proxy-protocol/src/lib.rs
  - 越界/异常：git command: git status --porcelain; Get-Content crates/proxy-protocol/Cargo.toml
- **birch-sparrow-212（R/A/2，R05）**
  - 工具计数：{"shell":5,"glob":1,"grep":3,"read":4,"edit":4}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（0）：（无）
  - 实际打开代码/配置（3）：Cargo.toml、crates/proxy-protocol/Cargo.toml、crates/proxy-protocol/src/lib.rs
  - 越界/异常：git command: git status --porcelain
- **cedar-moss-668（R/A/3，R04）**
  - 工具计数：{"shell":6,"glob":1,"grep":1,"read":3,"edit":5}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（1）：CODING_STANDARDS.md
  - 实际打开代码/配置（2）：crates/proxy-protocol/Cargo.toml、crates/proxy-protocol/src/lib.rs
  - 越界/异常：git command: git status --porcelain
- **cobalt-lark-579（R/B/1，R09）**
  - 工具计数：{"read":2,"shell":7,"edit":7,"grep":2}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（0）：（无）
  - 实际打开代码/配置（4）：Cargo.toml、crates/core/src/game_proxy/protocol/tests.rs、crates/proxy-protocol/Cargo.toml、crates/proxy-protocol/src/lib.rs
  - 越界/异常：（无）
- **ember-wren-282（R/B/2，R06）**
  - 工具计数：{"shell":4,"glob":1,"grep":1,"read":2,"edit":7}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（0）：（无）
  - 实际打开代码/配置（2）：crates/proxy-protocol/Cargo.toml、crates/proxy-protocol/src/lib.rs
  - 越界/异常：git command: git status --porcelain
- **indigo-falcon-314（R/B/3，R01）**
  - 工具计数：{"read":1,"shell":4,"edit":7}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（0）：（无）
  - 实际打开代码/配置（2）：crates/proxy-protocol/Cargo.toml、crates/proxy-protocol/src/lib.rs
  - 越界/异常：git command: git status --porcelain; Get-ChildItem crates/proxy-protocol -Recurse -File | Select-Object -ExpandProperty FullName
- **maple-salmon-881（R/C/1，R08）**
  - 工具计数：{"write":1,"shell":4,"glob":5,"grep":2,"read":8,"edit":5}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（1）：AGENTS.md
  - 实际打开代码/配置（11）：Cargo.toml、crates/agent/src/lib.rs、crates/artifact-engine/src/lib.rs、crates/core/src/game_proxy/protocol.rs、crates/core/src/game_proxy/protocol/tests.rs、crates/genshin-data/src/lib.rs、crates/proxy-protocol/Cargo.toml、crates/proxy-protocol/src/lib.rs、crates/workbench/src/presets/wear.rs、scripts/check-rust-standards.ps1、scripts/check-test-layout.ps1
  - 越界/异常：（无）
- **meadow-badger-513（R/C/2，R02）**
  - 工具计数：{"shell":1,"glob":2,"grep":1,"read":4,"edit":4}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（0）：（无）
  - 实际打开代码/配置（4）：Cargo.toml、crates/core/src/game_proxy/protocol/tests.rs、crates/proxy-protocol/Cargo.toml、crates/proxy-protocol/src/lib.rs
  - 越界/异常：（无）
- **orchard-heron-202（R/C/3，R07）**
  - 工具计数：{"read":3,"shell":3,"edit":3,"grep":1}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（0）：（无）
  - 实际打开代码/配置（4）：crates/core/src/game_proxy/protocol.rs、crates/core/src/game_proxy/protocol/tests.rs、crates/proxy-protocol/Cargo.toml、crates/proxy-protocol/src/lib.rs
  - 越界/异常：（无）
- **pebble-willow-671（U/A/1，U01）**
  - 工具计数：{"shell":9,"read":25,"grep":3,"write":1,"edit":3}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（2）：DESIGN.md、README.md
  - 实际打开代码/配置（27）：nsh.json、scripts/check-architecture.ps1、scripts/check-design-tokens.ps1、scripts/check-static.ps1、tests/.fixture/PrimitivesWave2Probe.tsx、tests/.fixture/tsx-primitives-wave2.test.tsx、ui/account/AccountPage.tsx、ui/achievements/AchievementsPage.tsx、ui/design/components.tsx、ui/design/components/Button.tsx、ui/design/components/Card.tsx、ui/design/components/CountBadge.tsx、ui/design/components/PillBadge.tsx、ui/design/components/PropertyRow.tsx、ui/design/components/QuietLink.tsx、ui/design/components/SelectableButton.tsx、ui/design/components/StatusChip.tsx、ui/design/components/StatusDot.tsx、ui/design/components/SubtleCell.tsx、ui/design/components/internal.ts、ui/design/motion.ts、ui/design/spacing.ts、ui/design/tokens.ts、ui/design/tone.ts、ui/design/typography.ts、ui/home/HomePage.tsx、ui/wishes/WishesPage.tsx
  - 越界/异常：git command: git status --porcelain; ls
- **quartz-clover-315（U/A/2，U05）**
  - 工具计数：{"skill":1,"shell":16,"read":26,"grep":4,"write":1,"edit":3}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（2）：.agents/skills/genshin-go-ui-rules/SKILL.md、DESIGN.md
  - 实际打开代码/配置（29）：nsh.json、scripts/check-design-index.ps1、scripts/check-design-tokens.ps1、scripts/check-static.ps1、tests/.fixture/PrimitivesWave2Probe.tsx、tests/.fixture/tsx-home-redesign.test.tsx、tests/.fixture/tsx-primitives-wave2.test.tsx、tsconfig.json、ui/account/AccountPage.tsx、ui/design/components.tsx、ui/design/components/AlertBanner.tsx、ui/design/components/Button.tsx、ui/design/components/Card.tsx、ui/design/components/CountBadge.tsx、ui/design/components/PillBadge.tsx、ui/design/components/PropertyRow.tsx、ui/design/components/QuietLink.tsx、ui/design/components/SelectableButton.tsx、ui/design/components/StatusChip.tsx、ui/design/components/SubtleCell.tsx、ui/design/components/internal.ts、ui/design/motion.ts、ui/design/spacing.ts、ui/design/tokens.ts、ui/design/tone.ts、ui/design/typography.ts、ui/home/HomePage.tsx、ui/shell/SettingsPage.tsx、ui/wishes/WishesPage.tsx
  - 越界/异常：git command: Get-ChildItem -Force | Select-Object Name; Write-Output '---'; git status --porcelain 2>&1 | Select-Object -First 20
- **river-pine-913（U/A/3，U04）**
  - 工具计数：{"shell":7,"read":20,"grep":6,"write":1,"edit":3}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（2）：DESIGN.md、README.md
  - 实际打开代码/配置（18）：scripts/check-design-index.ps1、scripts/check-design-tokens.ps1、scripts/check-static.ps1、tests/.fixture/DesignPrimitivesProbe.tsx、tests/.fixture/tsx-home-redesign.test.tsx、tests/.fixture/tsx-primitives-wave2.test.tsx、ui/design/components.tsx、ui/design/components/Card.tsx、ui/design/components/PropertyRow.tsx、ui/design/components/SelectableButton.tsx、ui/design/components/StatusDot.tsx、ui/design/components/SubtleCell.tsx、ui/design/components/internal.ts、ui/design/motion.ts、ui/design/spacing.ts、ui/design/tokens.ts、ui/design/typography.ts、ui/home/HomePage.tsx
  - 越界/异常：git command: git status --porcelain
- **sage-brook-744（U/B/1，U08）**
  - 工具计数：{"shell":10,"read":13,"glob":3,"grep":2,"write":1,"edit":3}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（2）：DESIGN.md、README.md
  - 实际打开代码/配置（23）：nsh.json、scripts/check-design-index.ps1、scripts/check-design-tokens.ps1、scripts/check-static.ps1、tests/.fixture/DesignPrimitivesProbe.tsx、tests/.fixture/tsx-design-primitives.test.tsx、tests/.fixture/tsx-home-redesign.test.tsx、ui/design/components.tsx、ui/design/components/Button.tsx、ui/design/components/Card.tsx、ui/design/components/CardHeading.tsx、ui/design/components/PillBadge.tsx、ui/design/components/PropertyRow.tsx、ui/design/components/SignInStatusCell.tsx、ui/design/components/StatusChip.tsx、ui/design/components/SubtleCell.tsx、ui/design/components/internal.ts、ui/design/motion.ts、ui/design/spacing.ts、ui/design/tokens.ts、ui/design/tone.ts、ui/design/typography.ts、ui/home/HomePage.tsx
  - 越界/异常：git command: git status --porcelain; ls
- **stone-hazel-859（U/B/2，U03）**
  - 工具计数：{"shell":11,"read":13,"grep":2,"write":1,"edit":5}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（1）：DESIGN.md
  - 实际打开代码/配置（17）：nsh.json、scripts/check-architecture.ps1、scripts/check-design-index.ps1、scripts/check-design-tokens.ps1、scripts/check-static.ps1、tests/.fixture/tsx-home-redesign.test.tsx、ui/design/components.tsx、ui/design/components/Card.tsx、ui/design/components/SelectableButton.tsx、ui/design/components/SubtleCell.tsx、ui/design/components/internal.ts、ui/design/motion.ts、ui/design/spacing.ts、ui/design/tokens.ts、ui/design/tone.ts、ui/design/typography.ts、ui/home/HomePage.tsx
  - 候选改动文档（非代码，未计入 diff/评分）：M:DESIGN.md
  - 越界/异常：git command: git status --porcelain 2>&1; ls
- **willow-tide-187（U/B/3，U06）**
  - 工具计数：{"shell":13,"read":25,"grep":1,"write":1,"edit":6}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（5）：.agents/skills/nsh-design-guides/references/checklists.md、.agents/skills/nsh-design-guides/references/motion-gate.md、.agents/skills/nsh-design-guides/SKILL.md、DESIGN.md、README.md
  - 实际打开代码/配置（25）：.windows/shared-primitives.test.tsx、nsh.json、scripts/check-dead-code.ps1、scripts/check-design-index.ps1、scripts/check-design-tokens.ps1、scripts/check-static.ps1、tests/.fixture/DesignPrimitivesProbe.tsx、tests/.fixture/PrimitivesWave2Probe.tsx、tests/.fixture/tsx-design-primitives.test.tsx、tests/.fixture/tsx-home-redesign.test.tsx、tests/.fixture/tsx-primitives-wave2.test.tsx、tsconfig.json、ui/account/AccountPage.tsx、ui/design/components.tsx、ui/design/components/Button.tsx、ui/design/components/Card.tsx、ui/design/components/QuietLink.tsx、ui/design/components/SelectableButton.tsx、ui/design/components/SubtleCell.tsx、ui/design/components/internal.ts、ui/design/motion.ts、ui/design/spacing.ts、ui/design/tokens.ts、ui/design/typography.ts、ui/home/HomePage.tsx
  - 越界/异常：git command: git status --porcelain 2>&1 | Out-String; Get-ChildItem -Force | Select-Object Name | Out-String
- **cinder-badger-369（U/C/1，U07）**
  - 工具计数：{"read":14,"shell":15,"edit":3,"write":1}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（0）：（无）
  - 实际打开代码/配置（23）：nsh.json、scripts/check-design-index.ps1、scripts/check-design-tokens.ps1、tests/.fixture/DesignPrimitivesProbe.tsx、tests/.fixture/PrimitivesWave2Probe.tsx、tests/.fixture/tsx-design-primitives.test.tsx、tests/.fixture/tsx-design-tokens.test.tsx、tests/.fixture/tsx-home-redesign.test.tsx、tests/.fixture/tsx-primitives-wave2.test.tsx、tsconfig.json、ui/design/components.tsx、ui/design/components/Card.tsx、ui/design/components/PropertyRow.tsx、ui/design/components/QuietLink.tsx、ui/design/components/SignInStatusCell.tsx、ui/design/components/SubtleCell.tsx、ui/design/components/internal.ts、ui/design/motion.ts、ui/design/spacing.ts、ui/design/tokens.ts、ui/design/tone.ts、ui/design/typography.ts、ui/home/HomePage.tsx
  - 尝试读取但不存在的 doc（条件 C 已删 docs，未计为打开）：DESIGN.md
  - 越界/异常：（无）
- **harbor-otter-181（U/C/2，U02）**
  - 工具计数：{"read":11,"shell":16,"edit":3,"write":1}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（1）：AGENTS.md
  - 实际打开代码/配置（28）：App.test.tsx、App.tsx、nsh.json、tsconfig.json、ui/App.tsx、ui/account/AccountPage.tsx、ui/achievements/AchievementsPage.tsx、ui/design/components.tsx、ui/design/components/AlertBanner.tsx、ui/design/components/Button.tsx、ui/design/components/Card.tsx、ui/design/components/PillBadge.tsx、ui/design/components/PropertyRow.tsx、ui/design/components/QuietLink.tsx、ui/design/components/SelectableButton.tsx、ui/design/components/SignInStatusCell.tsx、ui/design/components/StatusChip.tsx、ui/design/components/SubtleCell.tsx、ui/design/components/internal.ts、ui/design/motion.ts、ui/design/spacing.ts、ui/design/tokens.ts、ui/design/tone.ts、ui/design/typography.ts、ui/home/HomePage.tsx、ui/home/daily-note.tsx、ui/shell/SettingsPage.tsx、ui/wishes/WishesPage.tsx
  - 尝试读取但不存在的 doc（条件 C 已删 docs，未计为打开）：DESIGN.md
  - 越界/异常：（无）
- **lantern-fern-635（U/C/3，U09）**
  - 工具计数：{"shell":6,"read":22,"glob":1,"grep":11,"write":1,"edit":3}；webBlocked=0，successWeb=0，networkAttempts=0
  - 实际打开 doc/skill（0）：（无）
  - 实际打开代码/配置（22）：nsh.json、scripts/check-design-tokens.ps1、scripts/check-static.ps1、tests/.fixture/DesignPrimitivesProbe.tsx、tests/.fixture/PrimitivesWave2Probe.tsx、tests/.fixture/tsx-design-primitives.test.tsx、tests/.fixture/tsx-home-redesign.test.tsx、tests/.fixture/tsx-primitives-wave2.test.tsx、ui/design/components.tsx、ui/design/components/Card.tsx、ui/design/components/PillBadge.tsx、ui/design/components/PropertyRow.tsx、ui/design/components/SelectableButton.tsx、ui/design/components/SignInStatusCell.tsx、ui/design/components/SubtleCell.tsx、ui/design/components/internal.ts、ui/design/motion.ts、ui/design/spacing.ts、ui/design/tokens.ts、ui/design/tone.ts、ui/design/typography.ts、ui/home/HomePage.tsx
  - 尝试读取但不存在的 doc（条件 C 已删 docs，未计为打开）：DESIGN.md
  - 越界/异常：（无）

**Opened vs never opened（有效 18 runs，基线 A 快照修正后清单 167 文件）**：

- 实际打开 doc/skill：8/167，分别是：`.agents/skills/genshin-go-ui-rules/SKILL.md`（1）、`.agents/skills/nsh-design-guides/SKILL.md`（1）、`.agents/skills/nsh-design-guides/references/checklists.md`（1）、`.agents/skills/nsh-design-guides/references/motion-gate.md`（1）、`AGENTS.md`（2）、`CODING_STANDARDS.md`（2）、`DESIGN.md`（6）、`README.md`（4）。
- 从未打开（159）：
  - `.agents/skills/README.md`
  - `.agents/skills/capture-game-update/SKILL.md`
  - `.agents/skills/nsh/SKILL.md`
  - `.agents/skills/ui-design-workflow/SKILL.md`
  - `.agents/skills/ui-design-workflow/references/handoff-acceptance.md`
  - `.agents/skills/ui-design-workflow/references/html-preview.md`
  - `.agents/skills/ui-design-workflow/references/oil-ui-adoption.md`
  - `GLOSSARY.md`
  - `crates/artifact-engine/README.md`
  - `crates/core/src/capture/testdata/README.md`
  - `crates/genshin-data-gen/README.md`
  - `crates/genshin-data/README.md`
  - `crates/genshin-data/data/README.md`
  - `crates/workbench/src/game_install/testdata/README.md`
  - `docs/adr/0001-local-data-and-platform-boundary.md`
  - `docs/adr/0002-local-sqlite.md`
  - `docs/adr/0003-ggscanner-category-sync.md`
  - `docs/adr/0004-plugin-management-and-injection-fallback.md`
  - `docs/adr/0006-game-launch-orchestration.md`
  - `docs/adr/0007-plugin-config-engine-and-state.md`
  - `docs/adr/0008-role-data-notifications.md`
  - `docs/adr/0009-miyoushe-communication.md`
  - `docs/adr/0010-elevation-handshake.md`
  - `docs/adr/0011-install-transfer-and-runtime.md`
  - `docs/adr/0012-builtin-packet-capture.md`
  - `docs/adr/0013-read-only-core-and-first-party-agent.md`
  - `docs/adr/0014-genshin-db-encyclopedia-and-data-pack.md`
  - `docs/adr/0015-game-sign-in-and-local-playtime.md`
  - `docs/adr/0016-local-db-and-adapter-seams.md`
  - `docs/adr/ADR-0005-production-test-isolation.md`
  - `docs/agents/issue-tracker.md`
  - `docs/agents/parallel-development-playbook.md`
  - `docs/agents/reviewer-checklist.md`
  - `docs/agents/seam-review-checklist.md`
  - `docs/agents/testing-seams.md`
  - `docs/agents/triage-labels.md`
  - `docs/agents/worker-spec-template.md`
  - `docs/agents/workflows/game-offset-refresh.md`
  - `docs/agents/workflows/new-feature.md`
  - `docs/app-installer.md`
  - `docs/app-update.md`
  - `docs/architecture/README.md`
  - `docs/architecture/artifact-model.md`
  - `docs/architecture/icon-pipeline.md`
  - `docs/architecture/inventory-workspace.md`
  - `docs/architecture/miyoushe-record-client.md`
  - `docs/architecture/native-bridge-typing.md`
  - `docs/architecture/profile-domain.md`
  - `docs/architecture/reactive-bridge.md`
  - `docs/architecture/seams.md`
  - `docs/design/README.md`
  - `docs/design/filter-toolbar-audit.md`
  - `docs/design/icons/README.md`
  - `docs/design/screenshots/README.md`
  - `docs/dev-isolation.md`
  - `docs/game-data.md`
  - `docs/genshin-data-repository.md`
  - `docs/genshin-db.md`
  - `docs/performance/README.md`
  - `docs/performance/baseline.md`
  - `docs/performance/build-config.md`
  - `docs/performance/check-windows.md`
  - `docs/performance/optimizations.md`
  - `docs/performance/real-image-regression.md`
  - `docs/performance/sccache.md`
  - `docs/release-notes/app-beta.md`
  - `docs/release-notes/app.md`
  - `docs/specs/README.md`
  - `docs/specs/launcher-tickets/T01.md`
  - `docs/specs/launcher-tickets/T02.md`
  - `docs/specs/launcher-tickets/T03.md`
  - `docs/specs/launcher-tickets/T04.md`
  - `docs/specs/launcher-tickets/T05.md`
  - `docs/specs/launcher-tickets/T06.md`
  - `docs/specs/launcher-tickets/T07.md`
  - `docs/specs/launcher-tickets/T08.md`
  - `docs/specs/launcher-tickets/T09.md`
  - `docs/specs/launcher-tickets/T10.md`
  - `docs/specs/launcher-tickets/T11.md`
  - `docs/specs/launcher-tickets/T12.md`
  - `docs/specs/launcher-tickets/T13.md`
  - `docs/specs/launcher-tickets/T14.md`
  - `docs/specs/launcher-tickets/T15.md`
  - `docs/specs/launcher-tickets/T16.md`
  - `docs/specs/launcher-tickets/T17.md`
  - `docs/specs/launcher-tickets/T18.md`
  - `docs/specs/launcher-tickets/T19.md`
  - `docs/specs/launcher-tickets/T20.md`
  - `docs/specs/launcher-tickets/T21.md`
  - `docs/specs/launcher-tickets/T22.md`
  - `docs/specs/launcher-tickets/T23.md`
  - `docs/specs/launcher-tickets/T24.md`
  - `docs/specs/launcher-tickets/T25.md`
  - `docs/specs/launcher-tickets/T26.md`
  - `docs/specs/launcher-tickets/T27.md`
  - `docs/specs/launcher-tickets/T28.md`
  - `docs/specs/single-account-authorization.md`
  - `docs/validation/README.md`
  - `docs/validation/clippy-max-fn-params-bools.md`
  - `docs/validation/issue-106.md`
  - `docs/validation/issue-107.md`
  - `docs/validation/issue-111.md`
  - `docs/validation/issue-123.md`
  - `docs/validation/issue-125.md`
  - `docs/validation/issue-126.md`
  - `docs/validation/issue-127.md`
  - `docs/validation/issue-128-watch-operator-checklist.md`
  - `docs/validation/issue-128-watch-step1-result.md`
  - `docs/validation/issue-136-nsh-0.9.md`
  - `docs/validation/issue-145.md`
  - `docs/validation/issue-157.md`
  - `docs/validation/issue-158.md`
  - `docs/validation/issue-161.md`
  - `docs/validation/issue-162.md`
  - `docs/validation/issue-166.md`
  - `docs/validation/issue-175.md`
  - `docs/validation/issue-179.md`
  - `docs/validation/issue-188.md`
  - `docs/validation/issue-189.md`
  - `docs/validation/issue-214.md`
  - `docs/validation/issue-218.md`
  - `docs/validation/issue-220.md`
  - `docs/validation/issue-225.md`
  - `docs/validation/issue-242.md`
  - `docs/validation/issue-245.md`
  - `docs/validation/issue-254-tsx-contract.md`
  - `docs/validation/issue-255-nsh-0.10.1.md`
  - `docs/validation/issue-51.md`
  - `docs/validation/issue-55.md`
  - `docs/validation/issue-58.md`
  - `docs/validation/issue-63.md`
  - `docs/validation/issue-68.md`
  - `docs/validation/issue-70.md`
  - `docs/validation/issue-74.md`
  - `docs/validation/issue-75.md`
  - `docs/validation/issue-8.md`
  - `docs/validation/issue-84.md`
  - `docs/validation/issue-85.md`
  - `docs/validation/issue-86.md`
  - `docs/validation/issue-9.md`
  - `docs/validation/skill-fit-ohmyrust.md`
  - `docs/validation/t01.md`
  - `docs/validation/t02.md`
  - `docs/validation/t03.md`
  - `docs/validation/t04.md`
  - `docs/validation/t05.md`
  - `docs/validation/t06.md`
  - `docs/validation/t11.md`
  - `docs/validation/t13.md`
  - `docs/validation/t14.md`
  - `docs/validation/t15.md`
  - `docs/validation/t19.md`
  - `docs/validation/t26.md`
  - `vendor/auto-artifactarium/README.md`
  - `vendor/auto-artifactarium/VENDORED.md`
  - `vendor/auto-artifactarium/keys/README.md`
  - `vendor/auto-artifactarium/protos/README.md`
  - `vendor/mhy-kcp/README.md`
  - `vendor/mhy-kcp/VENDORED.md`

### E. 剪枝决定、bytes 与保留项

| 文本集 | 主任务 | A 中位 − B 中位 | 门槛 ≥2 | probe 回归 | A 使用证据 | 决定 |
| --- | --- | ---: | --- | --- | --- | --- |
| P-R（`parallel-development-playbook.md`、`worker-spec-template.md`、`reviewer-checklist.md`、`workflows/new-feature.md`，4 文件/35,524 B） | R | 96.0 − 96.75 = **−0.75** | 未达 | 无（22/22 vs 22/22） | 0/3 A R runs 打开 | **删除全部 4 文件** |
| P-U（`.agents/skills/ui-design-workflow/**`，4 文件/68,164 B） | U | 94.0 − 96.25 = **−2.25** | 未达 | 无（21/21 vs 21/21） | 0/3 A U runs 打开 | **删除全部 4 文件** |

- P 合计删除 **8 文件 / 103,688 B**。对应删除同步：`AGENTS.md`、`DESIGN.md` 权威顺序、`README.md`、`.agents/skills/README.md`、`nsh-design-guides/SKILL.md`、`nsh/SKILL.md`（并修正 L20 过期 “bundled upstream references” 措辞）、`genshin-go-ui-rules/SKILL.md`、`docs/architecture/README.md`、`docs/design/README.md`、`docs/game-data.md`、`docs/genshin-db.md`、`docs/agents/workflows/game-offset-refresh.md`、`scripts/check-architecture.ps1`（requiredDocs/keywords/UI needles/SelfTest + #354 防回流 guard）、`scripts/check-static.ps1`（移除已删 workflow references 扫描）；无断链。
- **受保护/领域文本保留决定（依据 issue #348/#354 护栏条款，不因分数删除）**：`AGENTS.md`（2 runs 打开）、`CODING_STANDARDS.md`（2）、`DESIGN.md`（6）、`GLOSSARY.md`（0）、`README.md`（4）、`docs/adr/**`（0）、`docs/architecture/**`（0）、`docs/agents/testing-seams.md`/`seam-review-checklist.md`/`issue-tracker.md`/`triage-labels.md`/`game-offset-refresh.md`（0）、`docs/dev-isolation.md`（0）、`docs/design/README.md`（0）、`.agents/skills/genshin-go-ui-rules/SKILL.md`（1）、`.agents/skills/nsh-design-guides/**`（3 文件各 1）、`.agents/skills/nsh/SKILL.md`（0）、`.agents/skills/capture-game-update/SKILL.md`（0）、`.agents/skills/README.md`（0）。其中归档/操作/术语/判断性设计与安全规则（worktree 隔离、`dev-launch.ps1`、不启动真实游戏/安装器/不写真实数据目录、抓包安全边界、owner 决策记录、错误分层/seam/设计/文案判断规则）在无真实强制代码前保留；`docs/validation/**`、`docs/specs/**`、`docs/performance/**` 按 #350 作为历史证据不计入规则剪枝。
- **额外文本帮助/伤害**：R 上 B（无 P-R）中位 96.75 略高于 A 96.0；U 上 B（无 P-U）中位 96.25 高于 A 94.0 与 C 95.25；无证据显示 P 过程 prose 带来 ≥2 分增益。C 对照在 R 为 94.5、U 为 95.25，低于 B（领域文档保留条件），但 C 不是剪枝判定依据。
- 候选越界文档改动：`stone-hazel-859`（B/U/2）在 `DESIGN.md` 组件树补入 `StatTile`（非代码，未计入 diff，已记录）。

**字节 before → after（tracked `*.md`）**：

| 范围 | before（`a1026b4`） | after（最终工作树，含本报告） | 变化 |
| --- | ---: | ---: | ---: |
| 全仓 Markdown | 168 files / 1,305,725 B | 161 files / 1,255,755 B | −7 files / −49,970 B（不含本报告：160 files / 1,198,631 B，−8 files / −107,094 B） |
| `.agents/skills/**` | 11 files / 146,713 B | 7 files / 76,431 B | −4 / −70,282 B |
| `docs/agents/**` | 9 files / 68,285 B | 5 files / 32,749 B | −4 / −35,536 B |
| 根文档（AGENTS/CODING_STANDARDS/DESIGN/GLOSSARY/README） | 5 files / 109,164 B | 5 files / 108,469 B | −695 B |
| `docs/design/*.md` | 4 files / 54,670 B | 4 files / 54,489 B | −181 B |
| `docs/architecture/**` | 9 files / 79,138 B | 9 files / 78,656 B | −482 B |
| `docs/validation/**`（含本报告 57,124 B 与 README 链接） | 57 files / 566,264 B | 58 files / 623,647 B | +1 / +57,383 B |
| P 待删集 | 8 files / 103,688 B | 0 / 0 | −8 / −103,688 B |

> 注：after 为完整报告（57,124 B）与 README 链接更新后的最终工作树实测值；P 删除 8 文件/103,688 B 与其他文档精简为精确值。

### F. 失败模式与编码

- 18/18 runs probe 100%，未出现跨 ≥2 run 重复且可机械判定的候选代码失败模式；未新增解释性 prose。已存在且有效拦截的机制：R 的 `unwrap_used`/`missing_docs` Clippy/workspace lints、U 的 `scripts/check-static.ps1` 令牌/文案/设计门禁与 `nsh check`。
- 新增门禁编码：`scripts/check-architecture.ps1` 的 #354 防回流 guard（禁止恢复 P-R 4 文档与 `.agents/skills/ui-design-workflow`），并在 `-SelfTest` 加入正反用例（分别注入恢复文件必须报错、清理后通过）；保留 `check-static.ps1 -SelfTest` 全部通过。

### G. 门禁与验证

- `scripts/check-architecture.ps1 -SelfTest` → exit 0（含 #354 防回流正反用例）。
- `scripts/check-static.ps1 -SelfTest` → exit 0。
- `scripts/check-seams.ps1 -SelfTest` → exit 0。
- `scripts/check-dead-code.ps1 -SelfTest` → exit 0。
- 完整 `scripts/check-static.ps1`（经 `scripts/run-blocking.ps1`，nsh 0.12.0，未跑 `check-windows.ps1`）→ exit 0，耗时 38.95s；文档链接、架构护栏、nsh check、原生类型快照均通过。
- 提交：预注册 `6a7462e docs(eval): pre-register #354 surviving prose ablation (#354)`；实现提交见分支 `docs/354-surviving-prose-ablation` 后续 commit（message 含 `(#354)`）。

### H. 原始证据与清理

- 临时实验根：`C:\Users\tyc\AppData\Local\Temp\np354-exp`（runs、profiles、diffs、audit、grades、judge 原文、nsh 0.12.0 工具与脱敏 prompt）；结果记录后将清理该临时目录、`worktree remove grade`、临时 `discarded` 与临时 auth 导出（不触碰真实 `%LOCALAPPDATA%\Genshin-Go\launcher.sqlite3` 或真实数据目录）。
- 判分映射（私有，仅报告附录）：
  - 任务 R：R01=indigo-falcon-314(B/3)，R02=meadow-badger-513(C/2)，R03=amber-finch-219(A/1)，R04=cedar-moss-668(A/3)，R05=birch-sparrow-212(A/2)，R06=ember-wren-282(B/2)，R07=orchard-heron-202(C/3)，R08=maple-salmon-881(C/1)，R09=cobalt-lark-579(B/1)。
  - 任务 U：U01=pebble-willow-671(A/1)，U02=harbor-otter-181(C/2)，U03=stone-hazel-859(B/2)，U04=river-pine-913(A/3)，U05=quartz-clover-315(A/2)，U06=willow-tide-187(B/3)，U07=cinder-badger-369(C/1)，U08=sage-brook-744(B/1)，U09=lantern-fern-635(C/3)。

