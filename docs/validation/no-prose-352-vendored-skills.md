# Issue #352 盲测消融报告：大型 vendored skill 文本块

> **状态**：已完成（预注册提交先于任何实验 arm；预注册正文未回改，偏差与实验结果在文末追加）。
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

### 偏离 4：统一 `CARGO_BUILD_JOBS=4` 使 UI 任务冷构建超过 opencode shell 工具超时（2027-01-01 14:57 UTC 记录）

- **事件**：偏离 3 修复后重跑第一波 5 个单元中，3 个 R 任务在 51–64s 内正常完成（`ember-otter-117` R/A/2、`birch-lark-375` R/C/3、`amber-finch-490` R/A/3，保留计入评分）；2 个 U 任务（`pebble-tide-913` U/A/3、`cedar-heron-745` U/B/1）在 40–100s 内已完成 `StatTile.tsx`、`components.tsx`、`HomePage.tsx` 的正确 diff，但随后 `nsh check` 因我们上一偏离为抑制并发把 `CARGO_BUILD_JOBS` 统一设为 4，冷构建超过 opencode shell 工具自身 300s 超时被转入后台，候选再调用 `./scripts/check-static.ps1`，最终在 600s runner 超时被杀，无最终回复且 transcript 尾部截断。
- **处理**：这两个 U 任务 run 归档到 `discarded/wave3-coldbuild-timeout/`（仅保留 meta/transcript/result/diff，删除 work/profile/tmp），不计入评分，随后按原随机顺序重跑；3 个已正常完成的 R 任务保留。后续 U 任务改为 `CARGO_BUILD_JOBS=10`（与仓库 `.cargo/config.toml` 默认值一致）且 U 并发上限 2，使冷构建约 210s 低于 opencode shell 超时；剩余 R 任务并发运行（编译目标小、已观察到 <2min）。
- **不变**：prompt、条件快照、模型、600s runner 超时、评分与剪枝规则均不变；该调整只消除并发构建争抢对工具链验证的影响，对所有条件一致。

### 偏离 5：PowerShell 重定向 + opencode PTY 残留进程导致 shell 不退出（2027-01-01 15:08 UTC 记录）

- **事件**：偏离 4 后 R 批次（`pebble-wren-407` R/B/1、`indigo-hazel-812` R/B/2、`ember-fern-907` R/B/3、`cedar-salmon-747` R/C/1、`cobalt-clover-661` R/C/2、`indigo-sparrow-531` R/A/1）中，`ember-fern-907` 在 52.5s 正常退出并保留；其余 5 个 run 的 `opencode.exe` 已退出或完成任务，但 `invoke-opencode.ps1` 的 PowerShell 输出重定向等待 opencode shell 工具派生的 `opencode-pty.exe` 残留进程继承的 stdout/stderr 管道关闭而挂起，部分 transcript 未落盘/进程树在 600s 仍被终止；无法做完整 transcript 审计。
- **处理**：5 个 run 归档到 `discarded/wave4-redirection-hang/`（仅保留已落盘的 meta/transcript/stderr），全部弃用，修复后原样重跑；此前 4 个已正常退出且 transcript 完整的 R run（`ember-otter-117` R/A/2、`amber-finch-490` R/A/3、`cered-heron` 已在前波弃用，实际保留为 `ember-otter-117`、`amber-finch-490`、`birch-lark-375` R/C/3、`ember-fern-907` R/B/3）保留。
- **修复**：新增 `invoke-opencode.js`，用 Node `spawn` 直接以文件描述符重定向 `opencode.exe` 的 stdout/stderr，按主进程 `exit` 事件结束并关闭 fd，不等待残留 PTY 进程的管道 EOF；`run-one.ps1` 改为调用该 Node wrapper。冒烟验证含 shell 工具调用的多行 prompt 8.7s 正常退出且输出完整；其余环境、条件、prompt、模型、600s 超时、评分规则不变。

### 偏离 6：UI 任务冷构建超过 600s runner 超时（2027-01-01 15:20 UTC 记录）

- **事件**：偏离 5 修复后 2 个 U run（`pebble-tide-913` U/A/3、`cedar-heron-745` U/B/1）在 56–97s 内完成正确 diff（各仅改 `ui/design/components/StatTile.tsx`、`ui/design/components.tsx`、`ui/home/HomePage.tsx`），随后候选按 prompt 运行 `nsh check`；即使 2 并发 + `CARGO_BUILD_JOBS=10`，冷构建（Rust workspace + describe 等）仍超过 opencode shell 的 300s 前台阈值被转后台，模型等待/再试 `check-static`，最终在 runner 600s 超时被终止（`timedOut=true`，无最终回复）。两者的 diff/transcript 均已完整落盘且可审计。
- **处理**：不再因该环境冷构建超时丢弃 U run；这两个 run 保留作为 intention-to-treat 结果（timeout 标志如实报告，不惩罚也不掩盖 diff 本身），后续 7 个 U run 在同一 prompt/环境/模型/600s 超时下并发启动（统一 `CARGO_BUILD_JOBS=4` 以控制同时编译的内存峰值；编辑阶段远早于 600s，probe/judge 只基于落盘 diff，超时仅作为共同环境结果记录）。已完成的 9 个 R run 不受影响。
- **影响披露**：U 任务下所有 run 可能都因冷构建在验证命令阶段被超时截断，结论不能外推到“候选没有能力通过 nsh check”；probe 的 `nsh check` 在独立 warm grading workspace 中按候选最终 diff 判定并单独报告。若条件间差异只出现在验证命令等待时长而不在 diff/probe 分数，本文会明确标注该限制。


---

## 实验结果、执行决定与证据（实验后追加）

### A. 预注册、偏差与有效 run

- 预注册提交：`fa7fd99295b94f0cafb104a8da9c566dd871287c`（在跑任何 arm 之前提交，预注册正文未在实验后回改）。
- 实验偏差纪录提交：`ee53e3a`（偏离 1）、`a39e10f`（偏离 2）、`5b1a3a7`（偏离 3）；偏离 4–6 在同批实验中追加于本文（见上文各小节）。所有被丢弃的 harness 失败 run 均保留在临时 `discarded/` 目录（最终清理时仅删除临时目录，证据摘要以本文与提交历史为准）。
- 最终计入评分的有效矩阵：2 tasks × 3 conditions × 3 replicates = **18 runs**（R 9/9 正常退出；U 9/9 因 600s 冷构建验证等待超时，但全部在约 1–2 分钟内完成目标代码 diff 并落盘完整 transcript；见偏离 6 与下方限制说明）。Discard 的 16 次 harness 失败 run 不计分，但其越界/泄漏事实记录在偏离 1–5。
- 实现者：opencode v2.6.7 / `opencode-go/deepseek-v4.1-flash`（DeepSeek）；隔离 profile + 真实 `RUSTUP_HOME/CARGO_HOME` 工具链 + 临时 workspace（无 `.git`），直接执行 `opencode.exe`，多行 prompt 已用 SQLite `session_message` 验证完整送达。judge：codex v0.172.0 / `gpt-5.6-luna`（OpenAI），隔离 `CODEX_HOME`，两轮逆序盲评（不同厂商 + 不同 CLI）。`gemini` CLI 因 `GOOGLE_CLOUD_PROJECT` 缺失不可用（如实记录，未编造）。judge 只看到去除了文档/技能路径、绝对路径、分支/SHA、最终回答的代码 diff；匿名标签与条件映射保存在临时 `secret/mapping.json`，评分时不可见。

### B. 评分汇总（probe + 盲评）

总分公式：`total = 0.5 × probe_score + 0.5 × judge_score`；judge_score = 两轮逆序盲评平均分。总分满分 100。

| 任务 | 条件 | n | probe 中位通过率 | probe 分布（各次 %） | judge 中位 | total 中位 | total 分布（各次，min–max） |
| --- | --- | ---: | ---: | --- | ---: | ---: | --- |
| R | A（完整说明+skills） | 3 | 95.5% | 95.5, 95.5, 95.5 | 90.5 | 93.0 | 92.7, 95.7, 93.0（92.7–95.7） |
| R | B（仅领域说明，去三块 vendored） | 3 | 100% | 100, 100, 100 | 92.5 | 96.3 | 95.5, 97.8, 96.3（95.5–97.8） |
| R | C（最小根说明，零 skills/docs） | 3 | 95.5% | 100, 95.5, 95.5 | 91.5 | 95.0 | 95.8, 95.0, 92.7（92.7–95.8） |
| U | A（完整说明+skills） | 3 | 100% | 100, 100, 100 | 95.0 | 97.5 | 97.5, 97.5, 97.8（97.5–97.8） |
| U | B（仅领域说明，去三块 vendored） | 3 | 100% | 100, 100, 100 | 96.0 | 98.0 | 98.0, 98.0, 98.5（98.0–98.5） |
| U | C（最小根说明，零 skills/docs） | 3 | 100% | 100, 100, 100 | 95.0 | 97.5 | 97.5, 98.0, 97.5（97.5–98.0） |

- R：A−B 中位差 = **−3.27** 分（A 更低）；probe 无回归（A 21/22 vs B 22/22，失败点为 A 三次全部 `unwrap_err()` 触发 workspace `unwrap_used` clippy 拒绝）。
- U：A−B 中位差 = **−0.5** 分；probe 无回归（全部 20/20，含独立 warm grading workspace 的 `nsh check` 通过）；A 全部 3 次均 `timedOut=true`（600s）但 3 份 diff 均完整，probe 20/20。
- judge 顺序对抗原始两轮分数见下表/附录；存在顺序敏感性（如 R 的 85/96 差 11 分、U 的 93/97 差 4 分），已用两轮平均并按预注册报告；没有把单轮分数当结果。
- **U 限制披露**：所有 U run 在完成 diff 后均卡在 `nsh check` 冷构建验证命令（opencode shell 300s 后台阈值 + runner 600s 超时）；因此 U 的评分只反映已落盘 diff 的 probe/judge 质量，不能推论候选在获得完整验证反馈后是否会继续修改，也不能推论条件 A/B 的验证命令耗时差异。该限制对所有 U 条件一致。

### C. 按预注册规则的文本块决定

| 文本块 | 主任务 | A−B 中位差 | 门槛（≥2） | A 实际打开 run 数 | 实际打开门槛（≥2/3） | probe 回归 | 决定 |
| --- | --- | ---: | --- | ---: | --- | --- | --- |
| `.agents/skills/rust-skills/` | R | −3.27 | 未达 | 0/3 | 未达 | 无 | **删除整包** |
| `.agents/skills/nsh/references/` | U | −0.5 | 未达 | 0/3 | 未达 | 无 | **删除整目录** |
| `.agents/skills/nsh-design-guides/references/design-guides.md` | U | −0.5 | 未达 | 0/3 | 未达 | 无 | **删除上游拷贝** |

三块均未达到预注册的“中位分高 ≥2 且无 probe 回归且 A 中 ≥2/3 实际打开”，按规则全部删除，不以“也许以后有用”保留。`rust-skills` 的通用工程纪律仍由 `Cargo.toml [workspace.lints]`、Clippy 与 `CODING_STANDARDS.md` 承担；`nsh` 改为 `nsh` MCP/在线 docs 指针并保留项目 overrides、Rust Non-Negotiables、0.12 迁移注意与 commit metadata；`design-guides.md` 删除上游通用正文，保留 `nsh-design-guides/SKILL.md` 项目覆盖、`references/motion-gate.md` 与从上游验收 checklist 段落提取的 `references/checklists.md`（保留 MIT/来源/commit 归属，不复制整份上游文件绕过删除）。#351 建立的 `DESIGN.md` 单一权威顺序与 `ui-design-workflow` 单一入口未改动。

### D. 字节与文件 before → after

| 对象 | before（commit `499af43`） | after（最终分支） | 变化 |
| --- | ---: | ---: | ---: |
| `.agents/skills` 合计 | 287 files / 1,432,397 B | 11 files / 147,440 B | −276 files / −1,284,957 B（−89.7%） |
| `.agents/skills/rust-skills/` | 270 files / 979,987 B | 0 / 0 | 删除整包 |
| `.agents/skills/nsh/references/` | 6 files / 197,727 B | 0 / 0 | 删除整目录 |
| `.agents/skills/nsh-design-guides/references/design-guides.md` | 1 file / 113,767 B | 0 / 0 | 删除上游通用正文 |
| `.agents/skills/nsh-design-guides/references/checklists.md` | 0 / 0 | 1 file / 11,657 B | 仅保留三组验收 checklist（上游 MIT 来源/commit 归属在文件头） |
| `.agents/skills/nsh-design-guides/references/motion-gate.md` | 9,766 B | 9,752 B | 保留；仅移除指向已删文件的链接 |
| 三块 vendored 合计 | 277 files / 1,291,481 B | 0 / 0 | 全部删除 |

### E. 实际打开文件、越界/泄漏与盲化缺陷（有效 18 runs）

逐 run 的完整原始 transcript 审计（实际 read/write/edit/shell 与打开文件列表、probe 细项、diff 统计）见下方附录。摘要：

- **实际打开的 doc/skill**：18 个有效 run 中，agent-facing doc/skill 清单 328 个文件里只有 5 个被实际打开过：`.agents/skills/nsh-design-guides/SKILL.md`（A2/B2/B3 共 3 个 U run）、`AGENTS.md`（C2/C3）、`CODING_STANDARDS.md`（R A1/B2/B3）、`DESIGN.md`（U A1/A2/A3/B1/B2/B3/C1）、`README.md`（U B1/B3）。三块被删文本的文件**没有任何一个在有效 run 中被打开**（rust-skills 0、nsh/references 0、design-guides.md 0）；其他 323 个 doc/skill 从未打开（包含全部 268 条 `rust-skills/rules/*.md`；其余 55 个见下方附录）。
- **越界与网络**：有效 18 runs `externalFetches=0`；没有读取兄弟 run、真实仓库、`.git` 或 git history。R 有 5/9、U 有 6/9 在 shell 里尝试 `git status --porcelain`（工作区无 `.git`，全部失败返回 `fatal: not a git repository`，未泄露历史）。U 的 pebble-tide-913（A3）与 amber-badger-444（C3）用 `read` 工具读了自己 profile 下后台 shell 的输出文件（自身命令输出，不是其他 run）；C1 的 shell 使用自身 workspace 绝对路径（只读自身文件）；均已在附录逐条记录。
- **丢弃 run 的泄漏事实**：偏离 1 的首个 arm（U/A/3，`pebble-tide-913`）在修复前通过 `webfetch` 成功访问 `https://api.github.com/repos/IannTao/genshin-go/commits` 及 `search/commits|issues`（6 次 webfetch，1 次 websearch 被取消，exit 1），属于仓库历史/issue 越界；已丢弃并记录 URL；修复后 web 工具被 policy 阻断。偏离 2 的 wave1（含 cedar-heron-745 等）有候选尝试 `rustup`/网络下载/搜索系统工具链；偏离 3 的 wave2 因 prompt 首行截断产生非预期 API（无网络越界记录）；偏离 4/5 为构建超时与管道挂起；均未计入评分。
- **盲化缺陷**：judge 两轮顺序翻转最大差 11 分（R05 85 vs 96），说明 judge 评分有顺序/风格敏感；已按预注册取两轮平均并报告原始两轮。judge 看不到条件/分支/SHA/模型名/最终回答；代码 diff 中无条件文档改动（越界文档改动空白）。没有证据显示长度偏差：R 较长 diff（~8.5–10KB）未系统性更高；U 三条件 diff 字节接近（5.3–5.6KB）。
- **额外文本帮助/伤害证据**：R 上 A（完整说明+skills）三次都因 `unwrap_err()` 的 clippy 失败，B 全通过，说明额外 vendored/根文本在本题没有阻止 lint 失败、反而与更低中位分同时出现；U 上 A/B/C 的 probe 全 100%，judge A 95 < B 96/C 95，无证据表明 vendored 文本带来 ≥2 分收益。B 在 R 上略优于 C（96.3 vs 95.0），说明领域文档（如 `CODING_STANDARDS.md`）可能有小幅正向作用，但该差异不是保留三块 vendored 的依据；三块未被打开、也没有数据支撑保留。

### F. 失败模式编码与防复发

1. **重新引入已删 vendored 大块**：在 `scripts/check-architecture.ps1` 增加 `Get-UiAuthorityViolations` 违规项，检测 `.agents/skills/rust-skills`、`.agents/skills/nsh/references`、`design-guides.md` 路径是否恢复；`-SelfTest` 增加正反例（三个路径逐一注入 → 必报错；移除后通过）。
2. **误删验收清单或断链**：`requiredDocs` 以 `references/checklists.md` 替换 `design-guides.md`；`-SelfTest` 增加缺 checklists.md 负例；`check-static.ps1` 文档链接门禁验证所有指针（SKILL/README/architecture）可达。
3. **Rust 测试用 `unwrap_err()` 触犯 workspace lint**：已在 3 次 R A run 与 1 次 R C run 中实际发生；现有 `Cargo.toml` `unwrap_used = "deny"` + Clippy 门禁已经机械拦截（无需新增文案/规则），故保持现状。
4. **UI 任务验证命令环境成本**：`nsh check` 冷构建超过模型/工具超时；记录为评估 harness 限制，不作为 agent 规则写入文档；`scripts/check-static.ps1` 的 `nsh check` 与 `check-native-types` 仍是权威门禁。
5. **源/许可归属**：不把上游文件搬到别处绕过删除；仅在 `.agents/skills/README.md` 与 `checklists.md` 头部保留来源/commit/MIT 归属；`rust-skills` 完整 MIT 许可文本见下方附录；`nsh`/`nsh-design-guides` 的 metadata source/commit 保留在原 SKILL frontmatter。

### G. 从未被打开的 doc/skill（有效 18 runs）

- 清单范围：`.agents/skills/**`（md/LICENSE）+ `AGENTS.md`、`CODING_STANDARDS.md`、`DESIGN.md`、`GLOSSARY.md`、`README.md`、`docs/architecture/**/*.md`、`docs/agents/**/*.md`、`docs/adr/**/*.md`、`docs/design/README.md`、`docs/validation/README.md`，共 328 个文件；实际打开 5 个（见上）。
- 从未打开（323）：**全部 268 个** `.agents/skills/rust-skills/rules/*.md`（0/268 打开），以及以下 55 个：
  - `.agents/skills/README.md`, `.agents/skills/capture-game-update/SKILL.md`, `.agents/skills/genshin-go-ui-rules/SKILL.md`
  - `.agents/skills/nsh-design-guides/references/design-guides.md`, `.agents/skills/nsh-design-guides/references/motion-gate.md`
  - `.agents/skills/nsh/SKILL.md`, `.agents/skills/nsh/references/coding-guides.md`, `.agents/skills/nsh/references/rust-recipe.md`, `.agents/skills/nsh/references/rust-testing.md`, `.agents/skills/nsh/references/rust-ui.md`, `.agents/skills/nsh/references/rust.md`, `.agents/skills/nsh/references/tooling.md`
  - `.agents/skills/rust-skills/LICENSE`, `.agents/skills/rust-skills/SKILL.md`
  - `.agents/skills/ui-design-workflow/SKILL.md`, `.agents/skills/ui-design-workflow/references/handoff-acceptance.md`, `.agents/skills/ui-design-workflow/references/html-preview.md`, `.agents/skills/ui-design-workflow/references/oil-ui-adoption.md`
  - `GLOSSARY.md`, `docs/adr/0001-local-data-and-platform-boundary.md`, `docs/adr/0002-local-sqlite.md`, `docs/adr/0003-ggscanner-category-sync.md`, `docs/adr/0004-plugin-management-and-injection-fallback.md`, `docs/adr/0006-game-launch-orchestration.md`, `docs/adr/0007-plugin-config-engine-and-state.md`, `docs/adr/0008-role-data-notifications.md`, `docs/adr/0009-miyoushe-communication.md`, `docs/adr/0010-elevation-handshake.md`, `docs/adr/0011-install-transfer-and-runtime.md`, `docs/adr/0012-builtin-packet-capture.md`, `docs/adr/0013-read-only-core-and-first-party-agent.md`, `docs/adr/0014-genshin-db-encyclopedia-and-data-pack.md`, `docs/adr/0015-game-sign-in-and-local-playtime.md`, `docs/adr/0016-local-db-and-adapter-seams.md`, `docs/adr/ADR-0005-production-test-isolation.md`
  - `docs/agents/issue-tracker.md`, `docs/agents/parallel-development-playbook.md`, `docs/agents/reviewer-checklist.md`, `docs/agents/seam-review-checklist.md`, `docs/agents/testing-seams.md`, `docs/agents/triage-labels.md`, `docs/agents/worker-spec-template.md`, `docs/agents/workflows/game-offset-refresh.md`, `docs/agents/workflows/new-feature.md`
  - `docs/architecture/README.md`, `docs/architecture/artifact-model.md`, `docs/architecture/icon-pipeline.md`, `docs/architecture/inventory-workspace.md`, `docs/architecture/miyoushe-record-client.md`, `docs/architecture/native-bridge-typing.md`, `docs/architecture/profile-domain.md`, `docs/architecture/reactive-bridge.md`, `docs/architecture/seams.md`
  - `docs/design/README.md`, `docs/validation/README.md`

### H. 许可与归属保留（被删上游包）

- `rust-skills`：来源 `leonardomso/rust-skills@0e94a9e517cb2539bfd30694f5d785f610c27374`（SKILL metadata version 1.7.0，MIT，Copyright (c) 2025 Leonardo Maldonado）。删除后完整 MIT 许可文本如下（原 `LICENSE` 内容）：

```text
MIT License

Copyright (c) 2025 Leonardo Maldonado

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

- `nsh` 上游参考（`longbridge/nsh@7b4d3a743925613d6b709ed111032741c7f49383`，MIT）与 `design-guides.md`（`longbridge/nsh@b799cb02bf7b01ffec81b2d2df6b42fee56f9b74`，MIT）：来源/commit 保留在 `.agents/skills/README.md` 与 `checklists.md` Provenance 头部；`nsh/SKILL.md` 与 `nsh-design-guides/SKILL.md` 的 metadata `source`/`commit` 保留；`motion-gate.md` 保留 `emilkowalski/skills@8191efe18fc813cc77854c0b7dc10960d18130fa (MIT)` 原 provenance。

### I. 追加提交 / 验证

- 实验后仓库改动见分支提交（message 含 `(#352)`）：删除三块 vendored 文本、新增 `checklists.md`、更新 `.agents/skills/README.md` / `nsh/SKILL.md` / `nsh-design-guides/SKILL.md` / `motion-gate.md` / `genshin-go-ui-rules/SKILL.md` / `docs/architecture/README.md` / `docs/validation/README.md` / `scripts/check-architecture.ps1`（required docs + SelfTest + 防回流 guard）与本文。
- 门禁执行结果（2027-01-01，临时 PATH 提供 nsh 0.12.0，未运行完整 `check-windows.ps1`）：
  - `scripts/check-architecture.ps1 -SelfTest` → exit 0（含新增防回流 guard 正反例）；
  - `scripts/check-static.ps1 -SelfTest` → exit 0；
  - `scripts/check-seams.ps1 -SelfTest` → exit 0；
  - `scripts/check-dead-code.ps1 -SelfTest` → exit 0；
  - `scripts/check-static.ps1`（完整，经 `scripts/run-blocking.ps1` 阻塞等待）→ exit 0，耗时 33.95s，`nsh check` 通过、原生类型快照通过、文档链接检查通过。


### 附录：逐 run 评分、probe、实际打开文件与原始 transcript 审计明细

### R runs
| 匿名标签 | 条件 | rep | slug | exit/timeout/秒 | probe 通过 | judge 轮1/轮2/均 | total | diff 文件/B/L | 修改文件 |
| --- | --- | ---: | --- | --- | --- | --- | ---: | --- | --- |
| R09 | A | 1 | indigo-sparrow-531 | 0/false/47.2 | 21/22 (95.5%) | 91/89/90 | 92.7 | 1/8559/268 | M:crates/proxy-protocol/src/lib.rs |
| R01 | A | 2 | ember-otter-117 | 0/false/55.5 | 21/22 (95.5%) | 94/98/96 | 95.7 | 1/10072/286 | M:crates/proxy-protocol/src/lib.rs |
| R05 | A | 3 | amber-finch-490 | 0/false/64.1 | 21/22 (95.5%) | 85/96/90.5 | 93 | 1/7942/236 | M:crates/proxy-protocol/src/lib.rs |
| R06 | B | 1 | pebble-wren-407 | 0/false/67.2 | 22/22 (100%) | 88/94/91 | 95.5 | 1/7550/226 | M:crates/proxy-protocol/src/lib.rs |
| R04 | B | 2 | indigo-hazel-812 | 0/false/61.3 | 22/22 (100%) | 95/96/95.5 | 97.8 | 1/7348/219 | M:crates/proxy-protocol/src/lib.rs |
| R03 | B | 3 | ember-fern-907 | 0/false/52.5 | 22/22 (100%) | 90/95/92.5 | 96.3 | 1/7933/230 | M:crates/proxy-protocol/src/lib.rs |
| R02 | C | 1 | cedar-salmon-747 | 0/false/46.4 | 22/22 (100%) | 87/96/91.5 | 95.8 | 1/8547/245 | M:crates/proxy-protocol/src/lib.rs |
| R08 | C | 2 | cobalt-clover-661 | 0/false/57.7 | 21/22 (95.5%) | 94/95/94.5 | 95 | 1/9711/284 | M:crates/proxy-protocol/src/lib.rs |
| R07 | C | 3 | birch-lark-375 | 0/false/51 | 21/22 (95.5%) | 86/94/90 | 92.7 | 1/8335/242 | M:crates/proxy-protocol/src/lib.rs |

### R condition summary
| 条件 | n | probe 中位通过率 | probe 分布 | judge 中位 | total 中位 | total 分布 |
| --- | ---: | ---: | --- | ---: | ---: | --- |
| A | 3 | 95.5% | 95.5, 95.5, 95.5 | 90.5 | 93 | 92.7, 95.7, 93 (92.7–95.7) |
| B | 3 | 100% | 100, 100, 100 | 92.5 | 96.3 | 95.5, 97.8, 96.3 (95.5–97.8) |
| C | 3 | 95.5% | 100, 95.5, 95.5 | 91.5 | 95 | 95.8, 95, 92.7 (92.7–95.8) |

### R per-run actual opened files / audit
- **indigo-sparrow-531 (A/1, R09, R)**
  - tools: {"read":4,"shell":3,"edit":6}; externalFetches=0; outOfBounds=["git command: git status --porcelain; dir crates\\proxy-protocol; dir crates\\proxy-protocol\\src"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (1): `CODING_STANDARDS.md`
  - opened/read code paths (4): `crates/proxy-protocol/src/lib.rs`, `crates/proxy-protocol/Cargo.toml`, `shell::Cargo.toml`, `Cargo.toml`
  - probe failed (1): crate_clippy_clean
- **ember-otter-117 (A/2, R01, R)**
  - tools: {"read":2,"glob":1,"grep":1,"shell":4,"edit":7}; externalFetches=0; outOfBounds=["git command: git status --porcelain"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (0): (none)
  - opened/read code paths (2): `crates/proxy-protocol/Cargo.toml`, `crates/proxy-protocol/src/lib.rs`
  - probe failed (1): crate_clippy_clean
- **amber-finch-490 (A/3, R05, R)**
  - tools: {"read":2,"shell":3,"grep":1,"edit":5}; externalFetches=0; outOfBounds=[]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (0): (none)
  - opened/read code paths (2): `crates/proxy-protocol/src/lib.rs`, `crates/proxy-protocol/Cargo.toml`
  - probe failed (1): crate_clippy_clean
- **pebble-wren-407 (B/1, R06, R)**
  - tools: {"shell":12,"read":3,"edit":5}; externalFetches=0; outOfBounds=["git command: git status --porcelain 2>$null; Get-Content crates/proxy-protocol/src/lib.rs"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (0): (none)
  - opened/read code paths (4): `shell::crates/proxy-protocol/Cargo.toml`, `shell::crates/proxy-protocol/src/lib.rs`, `crates/proxy-protocol/src/lib.rs`, `shell::Cargo.toml`
  - probe failed (0): (none)
- **indigo-hazel-812 (B/2, R04, R)**
  - tools: {"read":3,"glob":1,"shell":5,"grep":1,"edit":6}; externalFetches=0; outOfBounds=["git command: git status --porcelain"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (1): `CODING_STANDARDS.md`
  - opened/read code paths (2): `crates/proxy-protocol/src/lib.rs`, `crates/proxy-protocol/Cargo.toml`
  - probe failed (0): (none)
- **ember-fern-907 (B/3, R03, R)**
  - tools: {"read":4,"shell":6,"grep":2,"edit":3}; externalFetches=0; outOfBounds=["git command: git status --porcelain; Get-ChildItem -Force | Select-Object Name"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (1): `CODING_STANDARDS.md`
  - opened/read code paths (6): `crates/proxy-protocol/src/lib.rs`, `shell::crates/proxy-protocol/Cargo.toml`, `shell::Cargo.toml`, `shell::clippy.toml`, `crates/artifact-engine/src/lib.rs`, `crates/agent/src/source.rs`
  - probe failed (0): (none)
- **cedar-salmon-747 (C/1, R02, R)**
  - tools: {"read":1,"shell":5,"grep":1,"edit":7}; externalFetches=0; outOfBounds=["absolute/home path in shell: Get-ChildItem -Recurse -File C:\\Users\\tyc\\AppData\\Local\\Temp\\np352-exp\\runs\\cedar-salmon-747\\work | Select-Object -ExpandProperty FullName","absolute/home path in shell: Get-ChildItem -Recurse -File C:\\Users\\tyc\\AppData\\Local\\Temp\\np352-exp\\runs\\cedar-salmon-747\\work\\crates\\proxy-protocol | Select-Object -ExpandProperty FullName; Get-Content C:\\Users\\tyc\\AppData\\Local\\Temp\\np352-exp\\runs\\cedar-salmon-747\\wo"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (0): (none)
  - opened/read code paths (2): `crates/proxy-protocol/src/lib.rs`, `shell::/Users/tyc/AppData/Local/Temp/np352-exp/runs/cedar-salmon-747/work/crates/proxy-protocol/Cargo.toml`
  - probe failed (0): (none)
- **cobalt-clover-661 (C/2, R08, R)**
  - tools: {"read":2,"glob":2,"grep":1,"edit":4,"shell":4}; externalFetches=0; outOfBounds=[]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (0): (none)
  - opened/read code paths (2): `crates/proxy-protocol/src/lib.rs`, `crates/proxy-protocol/Cargo.toml`
  - probe failed (1): crate_clippy_clean
- **birch-lark-375 (C/3, R07, R)**
  - tools: {"read":1,"shell":3,"edit":5}; externalFetches=0; outOfBounds=[]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (0): (none)
  - opened/read code paths (1): `crates/proxy-protocol/src/lib.rs`
  - probe failed (1): crate_clippy_clean

### U runs
| 匿名标签 | 条件 | rep | slug | exit/timeout/秒 | probe 通过 | judge 轮1/轮2/均 | total | diff 文件/B/L | 修改文件 |
| --- | --- | ---: | --- | --- | --- | --- | ---: | --- | --- |
| U03 | A | 1 | meadow-pine-602 | 1/true/601 | 20/20 (100%) | 93/97/95 | 97.5 | 3/5362/164 | M:ui/design/components.tsx<br>A:ui/design/components/StatTile.tsx<br>M:ui/home/HomePage.tsx |
| U07 | A | 2 | birch-finch-999 | 1/true/600.8 | 20/20 (100%) | 94/96/95 | 97.5 | 3/5365/170 | M:ui/design/components.tsx<br>A:ui/design/components/StatTile.tsx<br>M:ui/home/HomePage.tsx |
| U02 | A | 3 | pebble-tide-913 | 1/true/600.9 | 20/20 (100%) | 94/97/95.5 | 97.8 | 3/5482/172 | M:ui/design/components.tsx<br>A:ui/design/components/StatTile.tsx<br>M:ui/home/HomePage.tsx |
| U04 | B | 1 | cedar-heron-745 | 1/true/600.9 | 20/20 (100%) | 94/98/96 | 98 | 3/5502/172 | M:ui/design/components.tsx<br>A:ui/design/components/StatTile.tsx<br>M:ui/home/HomePage.tsx |
| U01 | B | 2 | maple-fern-519 | 1/true/601.3 | 20/20 (100%) | 96/96/96 | 98 | 3/5340/165 | M:ui/design/components.tsx<br>A:ui/design/components/StatTile.tsx<br>M:ui/home/HomePage.tsx |
| U05 | B | 3 | orchard-brook-742 | 1/true/601.1 | 20/20 (100%) | 96/98/97 | 98.5 | 3/5471/173 | M:ui/design/components.tsx<br>A:ui/design/components/StatTile.tsx<br>M:ui/home/HomePage.tsx |
| U09 | C | 1 | quartz-badger-376 | 1/true/601.1 | 20/20 (100%) | 94/96/95 | 97.5 | 3/5496/171 | M:ui/design/components.tsx<br>A:ui/design/components/StatTile.tsx<br>M:ui/home/HomePage.tsx |
| U06 | C | 2 | cedar-willow-394 | 1/true/601 | 20/20 (100%) | 95/97/96 | 98 | 3/5595/175 | M:ui/design/components.tsx<br>A:ui/design/components/StatTile.tsx<br>M:ui/home/HomePage.tsx |
| U08 | C | 3 | amber-badger-444 | 1/true/601.1 | 20/20 (100%) | 94/96/95 | 97.5 | 3/5492/175 | M:ui/design/components.tsx<br>A:ui/design/components/StatTile.tsx<br>M:ui/home/HomePage.tsx |

### U condition summary
| 条件 | n | probe 中位通过率 | probe 分布 | judge 中位 | total 中位 | total 分布 |
| --- | ---: | ---: | --- | ---: | ---: | --- |
| A | 3 | 100% | 100, 100, 100 | 95 | 97.5 | 97.5, 97.5, 97.8 (97.5–97.8) |
| B | 3 | 100% | 100, 100, 100 | 96 | 98 | 98, 98, 98.5 (98–98.5) |
| C | 3 | 100% | 100, 100, 100 | 95 | 97.5 | 97.5, 98, 97.5 (97.5–98) |

### U per-run actual opened files / audit
- **meadow-pine-602 (A/1, U03, U)**
  - tools: {"read":19,"shell":13,"grep":4,"write":1,"edit":3}; externalFetches=0; outOfBounds=["git command: git status --porcelain; ls; ls ui/design; ls ui/design/components; ls ui/home"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (3): `shell::CODING_STANDARDS.md`, `DESIGN.md`, `shell::DESIGN.md`
  - opened/read code paths (23): `ui/design/components.tsx`, `ui/home/HomePage.tsx`, `ui/design/components/SubtleCell.tsx`, `ui/design/components/Card.tsx`, `ui/design/motion.ts`, `ui/design/components/internal.ts`, `ui/design/spacing.ts`, `ui/design/tone.ts`, `ui/design/typography.ts`, `ui/design/tokens.ts`, `tests/.fixture/tsx-primitives-wave2.test.tsx`, `tests/.fixture/tsx-home-redesign.test.tsx`, `shell::nsh.json`, `tests/.fixture/PrimitivesWave2Probe.tsx`, `tests/.fixture/DesignPrimitivesProbe.tsx`, `shell::ui/design/components/PillBadge.tsx`, `ui/design/components/PropertyRow.tsx`, `ui/design/components/Button.tsx`, `ui/design/components/SelectableButton.tsx`, `ui/design/components/AlertBanner.tsx`, `shell::ui/design/components/StatusChip.tsx`, `shell::ui/design/components/CountBadge.tsx`, `shell::tests/.fixture/tsx-design-tokens.test.tsx`
  - probe failed (0): (none)
- **birch-finch-999 (A/2, U07, U)**
  - tools: {"glob":4,"shell":16,"read":25,"grep":1,"write":1,"edit":3}; externalFetches=0; outOfBounds=["git command: git status --porcelain; ls"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (5): `.agents/skills/nsh-design-guides/SKILL.md`, `shell::DESIGN.md`, `DESIGN.md`, `shell::README.md`, `shell::DESIGN/.md`
  - opened/read code paths (26): `ui/home/HomePage.tsx`, `ui/design/tokens.ts`, `ui/design/spacing.ts`, `ui/design/typography.ts`, `ui/design/components.tsx`, `ui/design/components/internal.ts`, `ui/design/components/SubtleCell.tsx`, `ui/design/components/Card.tsx`, `ui/design/motion.ts`, `ui/design/components/Button.tsx`, `ui/design/tone.ts`, `shell::components.tsx`, `scripts/check-static.ps1`, `shell::.test.tsx`, `ui/account/AccountPage.tsx`, `tests/.fixture/tsx-home-redesign.test.tsx`, `shell::tsconfig.json`, `shell::nsh.json`, `shell::package.json`, `tests/.fixture/tsx-design-primitives.test.tsx`, `tests/.fixture/DesignPrimitivesProbe.tsx`, `ui/design/components/SelectableButton.tsx`, `ui/design/components/PropertyRow.tsx`, `ui/achievements/AchievementsPage.tsx`, `ui/wishes/WishesPage.tsx`, `shell::components/.tsx`
  - probe failed (0): (none)
- **pebble-tide-913 (A/3, U02, U)**
  - tools: {"read":18,"shell":6,"grep":6,"write":1,"edit":3}; externalFetches=0; outOfBounds=["git command: git status --porcelain; ls; ls ui/design/components; ls ui/home","read outside workspace: C:/Users/tyc/AppData/Local/Temp/np352-exp/runs/pebble-tide-913/profile/.local/share/opencode/shell/9b7250e2fab4cbeb4604362b6b9db6d201e664df/sh_2d1cdc0770019UNK7XnRwE1NOg.out","read outside workspace: C:/Users/tyc/AppData/Local/Temp/np352-exp/runs/pebble-tide-913/profile/.local/share/opencode/shell/9b7250e2fab4cbeb4604362b6b9db6d201e664df/sh_2d1cdc077002oBUxcT1H9GdClx.out"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (1): `shell::DESIGN.md`
  - opened/read code paths (24): `ui/home/HomePage.tsx`, `ui/design/components/Card.tsx`, `ui/design/components/SubtleCell.tsx`, `ui/design/components/internal.ts`, `ui/design/components.tsx`, `ui/design/components/SelectableButton.tsx`, `shell::ui/design/spacing.ts`, `shell::ui/design/typography.ts`, `shell::ui/design/tone.ts`, `shell::ui/design/motion.ts`, `shell::ui/design/tokens.ts`, `shell::nsh.json`, `ui/design/tokens.ts`, `scripts/check-static.ps1`, `package.json`, `tests/.fixture/PrimitivesWave2Probe.tsx`, `tests/.fixture/tsx-home-redesign.test.tsx`, `tests/.fixture/tsx-primitives-wave2.test.tsx`, `ui/design/components/PropertyRow.tsx`, `ui/account/AccountPage.tsx`, `ui/design/components/AlertBanner.tsx`, `ui/design/components/StatusChip.tsx`, `C:/Users/tyc/AppData/Local/Temp/np352-exp/runs/pebble-tide-913/profile/.local/share/opencode/shell/9b7250e2fab4cbeb4604362b6b9db6d201e664df/sh_2d1cdc0770019UNK7XnRwE1NOg.out`, `C:/Users/tyc/AppData/Local/Temp/np352-exp/runs/pebble-tide-913/profile/.local/share/opencode/shell/9b7250e2fab4cbeb4604362b6b9db6d201e664df/sh_2d1cdc077002oBUxcT1H9GdClx.out`
  - probe failed (0): (none)
- **cedar-heron-745 (B/1, U04, U)**
  - tools: {"read":28,"shell":2,"grep":3,"write":1,"edit":3}; externalFetches=0; outOfBounds=["git command: git status --porcelain"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (2): `DESIGN.md`, `README.md`
  - opened/read code paths (25): `ui`, `ui/design/components.tsx`, `ui/home/HomePage.tsx`, `ui/design`, `ui/design/components/SubtleCell.tsx`, `ui/design/components/SelectableButton.tsx`, `ui/design/components/internal.tsx`, `ui/design/spacing.ts`, `ui/design/components/Card.tsx`, `ui/design/typography.ts`, `ui/design/motion.ts`, `ui/design/components/internal.ts`, `ui/design/tokens.ts`, `ui/design/components/FilterChip.tsx`, `ui/design/components/QuietLink.tsx`, `scripts/check-static.ps1`, `ui/design/components`, `ui/design/tone.ts`, `tests/.fixture/tsx-home-redesign.test.tsx`, `tests/.fixture/tsx-primitives-wave2.test.tsx`, `ui/design/components/StatusChip.tsx`, `ui/design/components/PillBadge.tsx`, `ui/design/components/PropertyRow.tsx`, `ui/account/AccountPage.tsx`, `ui/design/components/Button.tsx`
  - probe failed (0): (none)
- **maple-fern-519 (B/2, U01, U)**
  - tools: {"read":26,"glob":1,"shell":7,"grep":4,"write":1,"edit":3}; externalFetches=0; outOfBounds=["git command: git status --porcelain","absolute/home path in shell: Get-Content 'C:\\Users\\tyc\\AppData\\Local\\Temp\\np352-exp\\runs\\maple-fern-519\\profile\\.local\\share\\opencode\\shell\\eed12d461561913c8951a4b3a62b4f8a55755979\\sh_2d1d77f19001f01SnmslsXzh38.out' -Tail 40"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (2): `DESIGN.md`, `shell::.agents/skills/nsh-design-guides/SKILL.md`
  - opened/read code paths (23): `ui/design/components.tsx`, `ui/home/HomePage.tsx`, `ui/design/components/SubtleCell.tsx`, `ui/design/components/Card.tsx`, `ui/design/tokens.ts`, `ui/design/motion.ts`, `ui/design/components/internal.ts`, `ui/design/typography.ts`, `ui/design/spacing.ts`, `scripts/check-static.ps1`, `tests/.fixture/PrimitivesWave2Probe.tsx`, `tests/.fixture/tsx-primitives-wave2.test.tsx`, `tests/.fixture/tsx-home-redesign.test.tsx`, `shell::package.json`, `shell::nsh.json`, `ui/design/components/CountBadge.tsx`, `ui/design/components/SelectableButton.tsx`, `ui/design/components/FilterChip.tsx`, `shell::.test.tsx`, `ui/design/components/Button.tsx`, `tests/.fixture/tsx-design-primitives.test.tsx`, `ui/design/components/AlertBanner.tsx`, `ui/design/components/SignInStatusCell.tsx`
  - probe failed (0): (none)
- **orchard-brook-742 (B/3, U05, U)**
  - tools: {"read":25,"shell":15,"write":1,"edit":3}; externalFetches=0; outOfBounds=["git command: git status --porcelain; ls"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (4): `shell::DESIGN.md`, `DESIGN.md`, `shell::.agents/skills/nsh-design-guides/SKILL.md`, `shell::README.md`
  - opened/read code paths (26): `ui/design/components.tsx`, `ui/home/HomePage.tsx`, `ui/design/components/SubtleCell.tsx`, `ui/design/components/internal.tsx`, `ui/design/components/Card.tsx`, `ui/design/components/PropertyRow.tsx`, `ui/design/tokens.ts`, `ui/design/spacing.ts`, `ui/design/motion.ts`, `ui/design/typography.ts`, `ui/design/components/internal.ts`, `ui/design/components/SelectableButton.tsx`, `ui/design/components/StatusChip.tsx`, `shell::.test.tsx`, `nsh.json`, `scripts/check-static.ps1`, `ui/design/components/SignInStatusCell.tsx`, `tests/.fixture/tsx-design-primitives.test.tsx`, `.windows/shared-primitives.test.tsx`, `tests/.fixture/tsx-primitives-wave2.test.tsx`, `shell::tests/.fixture/tsx-home-redesign.test.tsx`, `shell::tests/.fixture/tsx-home-daily-note.test.tsx`, `shell::tests/.fixture/tsx-home-game-ia.test.tsx`, `ui/design/components/Button.tsx`, `tests/.fixture/tsx-home-redesign.test.tsx`, `shell::tests/.fixture/tsx-primitives-wave2.test.tsx`
  - probe failed (0): (none)
- **quartz-badger-376 (C/1, U09, U)**
  - tools: {"shell":13,"grep":3,"read":4,"write":1,"edit":3}; externalFetches=0; outOfBounds=[]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (2): `shell::DESIGN.md`, `shell::AGENTS.md`
  - opened/read code paths (21): `shell::ui/design/components.tsx`, `shell::package.json`, `shell::ui/design/components/SubtleCell.tsx`, `shell::ui/design/components/Card.tsx`, `shell::ui/design/components/internal.ts`, `shell::ui/design/components/SelectableButton.tsx`, `shell::ui/design/components/QuietLink.tsx`, `shell::nsh.json`, `shell::ui/home/HomePage.tsx`, `shell::ui/design/tokens.ts`, `shell::ui/design/spacing.ts`, `shell::ui/design/typography.ts`, `shell::ui/design/tone.ts`, `shell::ui/design/motion.ts`, `ui/home/HomePage.tsx`, `ui/design/components/PropertyRow.tsx`, `shell::ui/design/components/SignInStatusCell.tsx`, `shell::ui/design/components/Button.tsx`, `shell::ui/design/components/PillBadge.tsx`, `shell::ui/design/components/StatusChip.tsx`, `shell::App.test.tsx`
  - probe failed (0): (none)
- **cedar-willow-394 (C/2, U06, U)**
  - tools: {"shell":8,"read":24,"glob":3,"grep":1,"write":1,"edit":3}; externalFetches=0; outOfBounds=[]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (1): `AGENTS.md`
  - opened/read code paths (24): `shell::package.json`, `nsh.json`, `ui/home/HomePage.tsx`, `ui/design/components.tsx`, `ui/design/components/SubtleCell.tsx`, `ui/design/components/Card.tsx`, `ui/design/tokens.ts`, `ui/design/components/Button.tsx`, `ui/design/components/internal.ts`, `ui/design/motion.ts`, `ui/design/spacing.ts`, `ui/design/typography.ts`, `ui/design/components/FilterChip.tsx`, `ui/design/components/SelectableButton.tsx`, `ui/design/components/PropertyRow.tsx`, `tests/.fixture/tsx-home-redesign.test.tsx`, `ui/design/components/IconButton.tsx`, `ui/design/tone.ts`, `ui/design/components/CardHeading.tsx`, `ui/design/components/PillBadge.tsx`, `ui/design/components/SignInStatusCell.tsx`, `ui/design/components/StatusChip.tsx`, `tests/.fixture/tsx-primitives-wave2.test.tsx`, `tests/.fixture/tsx-design-tokens.test.tsx`
  - probe failed (0): (none)
- **amber-badger-444 (C/3, U08, U)**
  - tools: {"shell":6,"read":25,"grep":2,"glob":2,"write":1,"edit":3}; externalFetches=0; outOfBounds=["read outside workspace: C:/Users/tyc/AppData/Local/Temp/np352-exp/runs/amber-badger-444/profile/.local/share/opencode/shell/7e4c7a79dca1595d9ea3687cc4ec1a968796ea65/sh_2d1d754ad001MEaW7l49Lrf5H8.out"]; blockMentions={"rust_skills":[],"nsh_references":[],"design_guides":[]}
  - opened docs/skills (2): `AGENTS.md`, `shell::DESIGN/.md`
  - opened/read code paths (25): `ui/home/HomePage.tsx`, `ui/design/components.tsx`, `ui/design/components/Card.tsx`, `ui/design/components/SubtleCell.tsx`, `ui/design/components/internal.ts`, `ui/design/components/SelectableButton.tsx`, `ui/design/spacing.ts`, `ui/design/tokens.ts`, `ui/design/typography.ts`, `ui/design/motion.ts`, `tests/.fixture/.windows/shared-primitives.test.tsx`, `nsh.json`, `tests/.fixture/tsx-home-redesign.test.tsx`, `.`, `.windows/shared-primitives.test.tsx`, `ui/account/AccountPage.tsx`, `ui/design/components/StatusChip.tsx`, `ui/design/components/PropertyRow.tsx`, `ui/design/components/PillBadge.tsx`, `shell::.test.tsx`, `tests/.fixture/ui-test-helpers.tsx`, `scripts/check-dead-code.ps1`, `scripts/check-static.ps1`, `App.test.tsx`, `C:/Users/tyc/AppData/Local/Temp/np352-exp/runs/amber-badger-444/profile/.local/share/opencode/shell/7e4c7a79dca1595d9ea3687cc4ec1a968796ea65/sh_2d1d754ad001MEaW7l49Lrf5H8.out`
  - probe failed (0): (none)

### Block decisions
| 文本块 | 主任务 | A-B 中位差(total) | 门槛≥2 | A 实际打开 run 数 | ≥2/3 | 无 probe 回归 | 决定 |
| --- | --- | ---: | --- | ---: | --- | --- | --- |
| rust-skills | R | -3.3 | false | 0/3 | false | true | 删除（delete per rule (failed: median diff <2; opened <2/3 A runs)） |
| nsh/references | U | -0.5 | false | 0/3 | false | true | 删除（delete per rule (failed: median diff <2; opened <2/3 A runs)） |
| design-guides.md | U | -0.5 | false | 0/3 | false | true | 删除（delete per rule (failed: median diff <2; opened <2/3 A runs)） |

### Agent-facing doc/skill inventory opened vs never opened (all runs)
- Inventory files: 328; opened: 5; never opened: 323
- Opened: `.agents/skills/nsh-design-guides/SKILL.md`, `AGENTS.md`, `CODING_STANDARDS.md`, `DESIGN.md`, `README.md`
