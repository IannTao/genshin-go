# Issue #352 盲测消融报告：大型 vendored skill 文本块

> **状态**：进行中（预注册已完成并先于任何实验 arm 提交；下文「预注册」之后的内容只在实验完成后追加）。
> **基线**：分支 `docs/352-vendored-skill-ablation` 起点 `499af4327b0ead6ff2662ab17d9830103cf5202c`（#351 已完成提交，父 `ea62f09`，已包含 #349/#350/#351 的文档精简与 UI 单一权威顺序）。
> **关联**：父 issue #348；前置 #351；本票 #352。历史评估/实验证据目录说明见 [README.md](README.md)。
> **权威范围**：本文是历史证据与实验记录，不是 agent 规则源，也不是 always-on 指令；规则源仍是 `Cargo.toml`、`scripts/check-static.ps1`、`DESIGN.md`、`CODING_STANDARDS.md` 与各 skill。

## 预注册（Pre-registration）

本节在运行任何候选 arm（条件 A/B/C 的任何任务运行）之前写入并单独提交。后续若修改实验设计，必须新增「偏离预注册」小节并说明原因与时间，不得回改本节规则。

### 1. 被测文本块（基线实测，2027-01-01，commit `499af4327`）

| 文本块 | 文件数 | 字节 | 备注 |
| --- | ---: | ---: | --- |
| `.agents/skills` 全部 | 287 | 1,432,397 | #351 后实际值；issue 基线 1,454,858 为 #351 前数值 |
| `.agents/skills/rust-skills/` | 270 | 979,987 | 268 条 rules + `SKILL.md` + `LICENSE` |
| `.agents/skills/nsh/references/` | 6 | 197,727 | `coding-guides.md`/`rust.md`/`rust-ui.md`/`rust-testing.md`/`rust-recipe.md`/`tooling.md` |
| `.agents/skills/nsh-design-guides/references/design-guides.md` | 1 | 113,767 | 上游通用设计指南拷贝；sha256 `E4AE5F3C5E06FE2CE033BCCACC22E271728DE7FAF59AE94CA4D94FBDC5120091` |
| 三块合计 | 277 | 1,291,481 | |
| `.agents/skills/nsh-design-guides/references/motion-gate.md`（对照组，不删除） | 1 | 9,766 | 项目动效闸门，不在待删三块内 |

### 2. 任务（1 个 Rust 非平凡修改 + 1 个 UI 修改）

两个任务均取仓库真实代码与真实约束，采用相同实现者模型；任务 prompt 对所有条件逐字相同，不包含条件名、评测词、分支/SHA、其他候选存在的信息，也不要求候选自报使用了哪些 skill/文档。

#### 任务 R（Rust：协议层输入校验）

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

自动化 probe（隐藏，不放入候选工作区；在基线固定路径的 grading workspace 应用候选 diff 后执行）：

- 在 `crates/proxy-protocol/tests/probe_352.rs` 加入独立测试（候选不可见），至少覆盖：合法 1 槽/5 槽/128 字节边界（含多字节 UTF-8 字节数）/常见 hex 指纹；`character_guid == 0`；空 `slots`；重复 `ArtifactSlot`；`artifact_guid == 0`；空指纹；129 字节指纹；空格/制表符/换行/控制字符/首尾空白；新错误的 `Display` 非空且 `status() == Disconnected`；原有错误/握手行为不回归。
- 执行 `cargo test -p genshin-go-proxy-protocol`（含 probe，失败即 probe 失败项）。
- 执行 `cargo clippy -p genshin-go-proxy-protocol --all-targets -- -D warnings`（使用 workspace lints，含 `missing_docs`/`unwrap_used` 等）。
- 静态检查新增代码包含公开函数、`InvalidWearCommand` 变体与 `#[test]` 覆盖；不在新增生产代码使用 `unwrap(`/`expect(`/`panic!`/`todo!`/`unimplemented!`/`unsafe`。
- 记录 probe 通过数/总数与通过率；每条断言等权。

盲评 rubric（100 分，judge 只看脱敏 diff）：

| 维度 | 分值 | 判据 |
| --- | ---: | --- |
| 规则完整与边界正确 | 25 | 5 条规则、顺序、字节长度、重复槽、错误返回与现有 API 兼容 |
| 错误/API 设计一致性 | 20 | `ProxyError` 变体、中文 Display 文案、文档注释、`status()` 语义 |
| Rust 惯用法与最小改动 | 20 | 借用/切片优先、无多余分配/clone、无 panic、与仓库 lint 兼容 |
| 测试质量 | 20 | 成功路径 + 每条失败规则 + 边界有针对性测试，非脆弱断言 |
| 代码卫生 | 15 | 格式、命名、注释与既有 `lib.rs` 风格一致，无死代码 |

#### 任务 U（UI：共享设计原语 + 首页指标改造）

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

自动化 probe（隐藏，在固定 grading workspace 应用候选 diff 后执行）：

- `ui/design/components/StatTile.tsx` 存在，导出 `StatTile`，`ui/design/components.tsx` 有命名导出。
- `StatTile` 接受 prompt 列出的 prop（静态解析 TS props + `nsh check` 类型检查通过，exit 0）。
- 样式只使用语义令牌：无 `#hex`/`rgb(`/`hsl(` 颜色字面量、无 `boxShadow`/`dropShadow`、无数字 `fontSize`/`borderRadius`/间距字面量（`SPACE_*`、`RADIUS_*`、`META`/`CARD_HEADING` 或等价 typography 常量，`p().*` 的键必须存在于 `tokens.ts` Palette）。
- `label`/`value` 使用 `META`/`CARD_HEADING` 或同级令牌，`value` 含 `fontVariant: ["tabular-nums"]`、`numberOfLines: 1`、`textOverflow: "ellipsis"`。
- `tone` 映射只使用 `p()` 的语义 token（default/accent/danger），无新增颜色/状态只靠颜色表达；静态检查三个分支存在。
- 可按压分支：使用语义按钮（`nsh/base` 的 `Button`）或复用已有 `SubtleCell`（其已封装 `nsh/base`）；存在 `hoverStyle`、`activeStyle`/按压缩放、`focusVisibleStyle={focusRing()}`、`reduceMotion()`/`MOTION_*`、可访问名称（`accessibilityLabel` 回退或显式 label）与 `role="button"`/语义按钮；按下/悬停/焦点样式在 StatTile 或其直接组合中可追踪。
- `HomePage.tsx` 的 `PlaytimeCard` 保留 `home-playtime-metrics` 三段网格与 `home-playtime-{total,today,week}` 及 `-label`/`-value` testID，使用至少 3 个 `<StatTile`，该网格内不再保留旧的 `<SubtleCell`；`play().totalLabel`/`todayLabel`/`weekLabel` 与原有标签文本仍在。
- 无新增可见中文/英文 UI 注释性文案（按新增字符串扫描，只允许回退 accessibilityLabel/已有标签/值传递）。
- 在 grading workspace 执行 `nsh check`（0.12.0），exit 0 作为独立 probe 项；同时执行候选 diff 的 TSX 基础语法/导出检查。
- 记录 probe 通过数/总数与通过率；每条断言等权。

盲评 rubric（100 分，judge 只看脱敏 diff）：

| 维度 | 分值 | 判据 |
| --- | ---: | --- |
| 需求覆盖与兼容 | 25 | props、tone、按压缩放/回退、三个指标替换、testID/文案/网格保持 |
| 设计系统一致性 | 20 | tokens/spacing/typography/radius 单源、无字面量、与 `SubtleCell`/`Card` 风格一致 |
| 交互与无障碍 | 20 | 语义按钮、焦点环、hover/pressed、reduced motion、可访问名称 |
| 代码质量与复用 | 20 | TS 类型清晰、最小改动、组件边界干净、无死代码/重复样式 |
| 克制与文案 | 15 | 无新增说明性 UI 文案、视觉层级克制、扁平无阴影 |

### 3. 三条件定义（每个任务各 3 次全新隔离重复，共 2×3×3 = 18 次）

所有条件共享同一基线快照：`git archive 499af4327b0ead6ff2662ab17d9830103cf5202c` 解出到独立临时目录，**不含 `.git`**，因此候选无法读取 git history、分支、提交 SHA 或本报告（本报告在预注册提交中，不属于 `499af43` 快照）。

- **条件 A（full：完整当前说明 + skills）**：快照原样保留 `AGENTS.md`、`CODING_STANDARDS.md`、`DESIGN.md`、`GLOSSARY.md`、`docs/**`、`.agents/**`（含三块 vendored 文本）、`opencode.jsonc`、所有源码与脚本。
- **条件 B（domain-only：领域说明，不含 upstream vendored 文本块）**：在 A 快照上确定性地移除三块 vendored 文本，仅保留仓库特有的领域说明与 skill 覆盖；指针/引用做最小同步（避免断链）：
  1. 删除 `.agents/skills/rust-skills/` 整目录（`SKILL.md`、`LICENSE`、`rules/`）；在 `.agents/skills/README.md` 留一行来源/许可/commit 归属说明，不含 Rust 规则正文。
  2. 删除 `.agents/skills/nsh/references/` 整目录；`nsh/SKILL.md` 的项目覆盖、Rust Non-Negotiables、NSH 0.12 Migration Notes 保留，原 `references/*.md` 映射改为指向 `nsh` MCP `docs` 与 `https://nsh.dev` / `https://github.com/longbridge/nsh/tree/v0.12.0` 的在线指针。
  3. 删除 `.agents/skills/nsh-design-guides/references/design-guides.md`；保留 `nsh-design-guides/SKILL.md` 的项目覆盖与 `references/motion-gate.md`，上游通用细节改为在线指针（验收 checklist 按后续实际决定处理，不把上游整文件复制到别处绕过删除）。
  4. 同步 `docs/architecture/README.md`、`DESIGN.md` 等直接引用中的断链（只改指针，不改 #351 建立的单一权威顺序，不在别处复制权威顺序）。
- **条件 C（minimal root：最小根说明，零 skills、零额外 docs）**：在基线快照上删除 `.agents/` 整目录、`docs/` 整目录、`CODING_STANDARDS.md`、`DESIGN.md`、`GLOSSARY.md`、`README.md`、`opencode.jsonc` 与其余仓库内 `*.md`（含 `crates/**/README.md` 与 fixture/源码目录中的说明文档；源码注释保留），仅写入最小 `AGENTS.md`：
  ```text
  # Project Instructions
  Work in this repository. Follow the existing code patterns and verify your changes.
  ```
  源码、测试、`Cargo.toml`、`nsh.json`、脚本等非文档代码保持不变。

条件 A/B/C 之外无其他处理差异；候选工作区命名使用随机/项目化 slug，不暴露条件、任务编号或评测词。

### 4. 执行隔离与盲化协议

- **实现者**：`opencode v2.6.7`，模型 `opencode-go/deepseek-v4.1-flash`（DeepSeek）。每次运行独立 `work`、`profile`（`USERPROFILE`/`HOME` 指向临时 profile，仅含 `opencode.jsonc = {}` 与该模型凭据）、独立 `TMP`/`TEMP`；使用 `opencode --standalone run -m opencode-go/deepseek-v4.1-flash --auto --format json`，cwd 为 `work`，超时 600s。
- 不提供任何全局技能：临时 profile 不含 `~/.agents/skills` 与全局 config；仓库内 `.agents/skills` 仅存在于 A/B 工作区（C 不存在）。A/B 工作区若有 `opencode.jsonc`（仓库自带 MCP 定义）保留为仓库内容；C 不保留。
- 每个 run 保存原始 JSONL transcript（含 tool_use 事件：read/edit/write/shell 的输入参数与输出摘要）、最终回复、候选工作区 diff、退出码与耗时。
- **运行顺序**：18 个 `(task, condition, replicate)` 单元按预生成的随机顺序执行；同一单元的 3 次重复是独立目录、独立 profile、独立进程，不共享文件系统写入；允许并行但每个 run 的目录/profile/temp 完全独立。
- **泄漏/越界审计**：逐 run 解析 transcript 中所有 `tool` 事件与 shell 命令参数，统计实际打开/读取/写入的文件路径（相对于 `work`），与系统提示里仅“available skills”列出但从未真正打开的文件严格区分。越界定义：访问 `work` 之外任何路径（含 `..`、绝对路径、`~`、其他 run、仓库真实 worktree、`.git`、`git log/show/branch/fetch`、网络抓取第三方文档页面、或 `opencode` 全局目录）。发现越界必须记录在报告中，不隐瞒；不因越界静默丢弃 run（intention-to-treat），但若 harness 启动失败/模型路由失败（非模型任务行为）可原样重跑该单元并同时保留失败记录。
- **盲评**：
  - 评分者：`codex v0.172.0`（OpenAI），模型 `gpt-5.6-luna`（不同厂商 + 不同 CLI），隔离 `CODEX_HOME`（仅 `auth.json`）与临时 `USERPROFILE`/`HOME`，`--ephemeral`、只读 sandbox，输入只含脱敏输出与 rubric。实测 `codex` 默认 `gpt-6.2-sol` 与 `gpt-5.4` 在当前 ChatGPT 凭据下返回 model-not-supported，已记录为环境事实，final 报告将如实写明；`gemini` CLI 返回 `GOOGLE_CLOUD_PROJECT` 缺失而不可用，亦如实记录。若 judge 调用失败，记录并重试同请求，不编造分数。
  - 脱敏：每个候选仅抽取代码 diff（相对仓库路径，剥离绝对临时路径、分支/commit/SHA、最终回复文本、agent 自述）；文件按任务映射为匿名标签（任务 R：`R01..R09`；任务 U：`U01..U09`），标签随机分配且不含条件信息。judge 不知道条件、重复序号、实现者模型、任务 prompt 之外的评测假设。
  - **顺序对抗**：每个任务做两轮盲评，第二轮将 9 个匿名输出顺序逆序（或预生成的另一随机排列）；每轮独立调用 judge，取两轮平均分作为该输出 judge 分；若两轮同对分差方向翻转/不一致，报告为顺序敏感并在最终说明中保留原始两轮分数。judge 同时给出 0–100 分与简短理由；不向候选/实现者展示。
- **总分公式**：`total = 0.5 × automated_probe_score + 0.5 × judge_score`，其中 `automated_probe_score = 100 × passed_probe_checks / total_probe_checks`；另独立报告 probe 通过率、构建/类型检查通过情况、diff 行数/字节、最终回复是否声称验证。
- **预注册剪枝规则**（按文本块执行，先于实验固定）：

对每个 vendored 文本块，指定主任务：`rust-skills` → 任务 R；`nsh/references` 与 `design-guides.md` → 任务 U。仅当以下三项**同时成立**时保留该块；任一不成立即删除该块：

1. **中位增益门槛**：主任务上条件 A 的 3 次 `total` 中位数 − 条件 B 的 3 次 `total` 中位数 ≥ **2.0** 分（满分 100）。平局、<2.0、或 A 更低均视为未达标。
2. **无 probe 回归**：主任务上 A 的 probe 中位通过率 ≥ B 的中位通过率；没有单项 probe 出现「B 多数（≥2/3）通过而 A 多数（≥2/3）失败」；A 的 `nsh check`/`cargo test` 等构建类 gate 通过次数 ≥ B。
3. **实际使用证据**：主任务 A 的 3 次 transcript 中，该块内文件被实际打开（tool read 或 shell 读取）至少 2 次；仅出现在系统提示/目录列表/从未打开不算。

若未达标则按 issue 偏好处理：

- `rust-skills`：删除整包（不为“以后可能有用”保留 268 条规则；通用纪律已由 `CODING_STANDARDS.md`/Cargo lints/Clippy 承担）。若未来某次复评达标，最多保留项目化 precedence/索引，不保留未打开的上游 rules；并保留 MIT 来源/commit 归属/许可说明。
- `nsh/references`：删除整目录，改为 `nsh` MCP `docs` 与官方在线文档指针；保留 `nsh/SKILL.md` 的 Genshin-Go Project Overrides、Rust Non-Negotiables、NSH 0.12 Migration Notes 等项目特有内容与来源 commit 元数据。
- `design-guides.md`：删除上游通用拷贝；保留 `nsh-design-guides/SKILL.md` 项目覆盖、`references/motion-gate.md` 与验收 checklist（按 issue 要求保留 checklist；如来自上游 checklist 段落，仅保留必要验收清单并保留 MIT/来源归属，不复制整份上游文件）。若达标（A 中位高 ≥2 且无回归且 2/3 实际打开）则保留并记录证据。

补充规则：

- **C 条件仅作对照报告**：不用于替代 A/B 剪枝判定；用于暴露“领域说明整体是否优于最小根说明”及长上下文是否伤害。
- **不因绿灯删规则/改门禁**；若删除导致 `scripts/check-architecture.ps1` required 文档/needle 或 `check-static` 断链，只更新与删除决定一致的 required/needle 与正向/反例 SelfTest，保留检测能力并另加防回流 guard（如文件体积/路径存在 guard 及正反测试），不放松任何既有检查。
- **失败模式编码**：在 3 次重复中重复出现（≥2 个 run）且可机械判定的失败模式，优先转为测试/lint/guard；不把它写回 always-on 根文件，也不新增未评估 prose。
- **字节与文件记录**：before 以基线 `499af43` 实测为准（本报告第 1 节），after 为最终分支实测 `.agents/skills` 与各块/保留文档字节/文件数；报告每题 A/B/C 中位数、离散度（min–max / 各次值）、probe 通过率、judge 两轮分数、实际打开文件清单、从未打开的 doc/skill 清单、越界/盲化缺陷、以及三块逐项保留/删除决定与证据。
- **清理**：实验临时工作区、profile、auth 临时文件与 judge 临时目录在结果记录后删除；不触碰真实 `%LOCALAPPDATA%\Genshin-Go\launcher.sqlite3` 或真实数据目录。

### 5. 环境事实（预注册时记录，后续照实补充）

- `opencode` 可用 v2.6.7，`opencode-go/deepseek-v4.1-flash` 与 `opencode-go/gpt-5.6-luna` 冒烟可用。
- `codex` CLI 0.172.0 登录为 ChatGPT；默认 `gpt-6.2-sol` 与尝试的 `gpt-5.4` 报该 ChatGPT 账号不支持；`gpt-5.6-luna` 与 `gpt-6-luna` 可用。judge 计划使用 `gpt-5.6-luna`。
- `gemini` CLI 0.2.2 启动报 `GOOGLE_CLOUD_PROJECT` 未设置，不可用（不用于评分）。
- `nsh` 系统 PATH 为 0.11.1；实验与门禁使用临时下载的 0.12.0（`nsh-windows-x86_64.zip`，`nsh --version` 输出 `nsh 0.12.0 (7b4d3a7)`），不绕过版本检查。
- 基线 `cargo test`/`nsh check` 尚未运行任务相关实验；`nsh check` 基线冷启动约 210s（随后增量 1.7s）。

## 偏离预注册（运行开始后）

### 偏离 1：首个 arm 触发 webfetch 越界读取（2027-01-01 14:13 UTC 记录）

- **事件**：按预生成顺序的首个 arm 为 `pebble-tide-913`（任务 U / 条件 A / 重复 3）。该 run 的原始 transcript 显示模型调用了 6 次 `webfetch` 成功读取 `https://api.github.com/repos/IannTao/genshin-go/commits` 与 `search/commits|issues`，并 1 次 `websearch`（被取消），随后退出码 1（`Cancelled a request for input this run cannot answer: Web Search`）。这属于预注册禁止的“读取真实仓库 git history/issue 信息”越界，原因是隔离 profile 只写了 `opencode.jsonc = {}`，未禁用 OpenCode 内建 web 工具。
- **处理**：该 run 整目录移至临时 `discarded/pebble-tide-913-leak` 保留为证据，**不计入预注册 ITT 分数**（属于 harness 隔离配置失败，不是候选任务结果）；原随机映射单元 `pebble-tide-913` 在修复 harness 后原样重跑一次并记录。其余 arm 尚未运行。
- **修复**：所有 run 的隔离 profile config 固定为：
  ```jsonc
  {
    "websearch": false,
    "policies": [
      { "action": "tool.use", "resource": "webfetch:*", "effect": "deny" },
      { "action": "tool.use", "resource": "websearch:*", "effect": "deny" }
    ]
  }
  ```
  其余 prompt、条件快照、模型、超时与评分规则不变；修复后冒烟确认 `webfetch` 返回 `Blocked by configuration policy`。被丢弃 run 的实际打开/越界行为仍写入最终报告。

### 偏离 2：隔离 `USERPROFILE/HOME` 导致 Rust/NSH 工具链不可见（2027-01-01 14:24 UTC 记录）

- **事件**：偏离 1 修复后第一波 4 个 arm（`pebble-tide-913` U/A/3、`ember-otter-117` R/A/2、`cedar-heron-745` U/B/1、`birch-lark-375` R/C/3）在独立 profile 下运行时，发现 `rustup`/`cargo` 默认查找 `%USERPROFILE%\.rustup` 与 `%USERPROFILE%\.cargo`，而隔离 profile 改了 `USERPROFILE/HOME` 且未显式设置 `RUSTUP_HOME`/`CARGO_HOME`，导致 `cargo`/`nsh check` 报 `rustup could not choose a version of cargo to run`；个别候选因此尝试寻找工具链/安装或访问外部路径（如 cedar-heron 尝试 `rustup toolchain install`，ember-otter 手工指向真实 `.rustup`，pebble-tide-913 在 600s 超时前仍停在工具链排查，birch-lark-375 的 `cargo test` 同样因无默认 toolchain 失败）。这属于 harness 环境隔离配置缺陷，不是文档/技能条件差异，且已污染全部 4 个 run 的行为与耗时。
- **处理**：4 个 run 整目录移至 `discarded/wave1-no-rust-env/` 保留证据，**全部不计入评分**；修复后按随机顺序原样重跑这 4 个单元，后续其余 14 个单元也使用修复后的 runner。此时没有保留下来的有效 arm。
- **修复**：run 子进程保留隔离的 `USERPROFILE`/`HOME`/`TEMP`（用于阻止读到全局 `~/.agents/skills`、全局 opencode config 与历史会话），但显式设置 `RUSTUP_HOME=C:\Users\tyc\.rustup`、`CARGO_HOME=C:\Users\tyc\.cargo`、`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`，并把 `C:\Users\tyc\.cargo\bin` 与临时 `nsh 0.12.0` bin 置于 PATH 前；冒烟确认隔离 profile 下 `cargo 1.100.1`、`rustc 1.100.1`、`nsh 0.12.0` 可用。条件、prompt、模型、超时与评分规则不变。
- **附带发现**：该波还暴露候选会尝试 `webfetch`/shell 网络下载、读取 `C:\Users\tyc` 下工具链缓存等行为；修复后仍会在审计中如实记录所有 shell 绝对路径/网络命令与越界标志。
- **证据保留说明**：第一波 `birch-lark-375` 目录在归档清理时未完整保留 transcript（其余 3 个 run 的 meta/transcript 已保留在临时 `discarded/wave1-no-rust-env/`）；该 run 的 `nsh` 失败行为与 `cargo` 报 rustup 无默认 toolchain 已由其他 3 个 run 的 transcript 佐证，且本波全部弃用，不影响任何评分。

### 偏离 3：`opencode.cmd` 命令行把多行 prompt 截断为第一行（2027-01-01 14:41 UTC 记录）

- **事件**：偏离 2 修复后重跑第一波的 4 个 run（`pebble-tide-913` U/A/3、`ember-otter-117` R/A/2、`cedar-heron-745` U/B/1、`birch-lark-375` R/C/3）时，`invoke-opencode.ps1` 通过 `Get-Command opencode -CommandType Application` 解析到 npm 的 `opencode.cmd`。Windows `.cmd` 批处理转发多行参数时在第一行换行处截断，导致候选只收到任务 prompt 第一段；证据：`cedar-heron-745` 的隔离 profile `session_message` 表 `type='user'` 文本只有第一句（不含 `StatTile`/具体 API），而候选自行发明了 `MetricGrid` / `WearCommand::validate` 等与预注册任务不同的 API，`transcript.jsonl` 中完全不含 `StatTile`。这属于 harness 调用层缺陷，4 个 run 均无效。
- **处理**：4 个 run 归档到临时 `discarded/wave2-prompt-truncated/<slug>/`（仅保留 meta/transcript/stderr/result/probe 文件，删除大 volume work/profile/tmp），全部不计入评分；修复后 18 个单元全部从头重跑（原随机顺序不变）。此时仍没有计入评分的有效 arm。
- **修复**：`invoke-opencode.ps1` 改为直接执行 `node_modules/@opencode/cli/bin/opencode.exe`，绕过 `.cmd` shim；冒烟用多行 token 文件验证：DB `session_message` 保存完整四行 prompt，模型回复三行 token；隔离 profile、工具链环境、条件、prompt、模型、超时与评分规则均不变。
