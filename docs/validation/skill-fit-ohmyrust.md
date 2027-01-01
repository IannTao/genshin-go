# Rust 工程类 Skill 适配评估报告：ohmyrust（Genshin-Go）

> **状态**：一次性评估报告（历史证据），Issue #350 自 `docs/agents/` 迁入 `docs/validation/`；仅作历史证据与追溯，不作为 agent 规则源；现行结论见 [CODING_STANDARDS.md](../../CODING_STANDARDS.md)。
> **过期事实勘误（2027-01-01）**：当前仓库未跟踪 `skills-lock.json`；下文关于该锁文件锁定 `nsh` / `nsh-design-guides` 的陈述为评估当时情况，已过期。项目内 skill 以 `.agents/skills/` 为准。
>
> **评估范围**：GitHub 仓库 `agnogad/ohmyrust`（HEAD `cef2cfad`，2026-12-06；`package.json` v0.1.0；MIT）。它只提供 **1 个 skill**（`skills/ohmyrust/`），外加 7 篇 `references/`、6 个零依赖 Node 脚本、5 份 `assets/` 模板与 1 个跨 agent 安装器。
> **评估基线**：Genshin-Go Windows 桌面工作台（Rust workspace + NSH），`AGENTS.md`、`CODING_STANDARDS.md`、`scripts/check-windows.ps1`、`scripts/check-static.ps1`、根 `Cargo.toml` 的 `[workspace.lints]`，以及 `.agents/skills/` 现有五个 skill。
> **核查方式**：已完整拉取仓库并逐字通读 `README.md`、`SKILL.md`、全部 7 篇 reference、全部 6 个脚本与 5 份 assets；并在本机对本仓库真实执行了一次只读的 `audit`（未安装、未写入、未改动任何文件），以实测数据核对规则命中质量。
> **约束**：本文只做取舍评估与落地建议。本次不安装任何外部 skill、不修改 `AGENTS.md`、不修改 `CODING_STANDARDS.md`、不改代码、不动 `.agents/skills/`。

---

## 一、结论摘要

1. **ohmyrust 不是 skill 集合，而是一套「绿地 Rust 项目」工具包**。它的 41 行 `SKILL.md` 只是一张路由表（`new` → `init` → `doctor` → `audit` → `clean` → `gate` → `port`），重量全在「从 0 建项目 + 通用 Cargo 门禁 + 换栈移植」；本仓库是已成型的 Windows 桌面 workspace，两条前提都不成立。
2. **结论：0 个 skill 直放 `.agents/skills/`；3 条能力以「改写成本项目口径」的形式并入现有文档 / 脚本 / CI。** 整包安装是负收益：`gate` 会形成第二套更弱门禁，`init` 会往 `Cargo.toml` 追加更弱的 lint 集并写 Linux 链接器与 Ubuntu CI，`crate-stack.md` 推荐的 `anomalyco/rune` 与 NSH 是互斥的替代关系。
3. **最关键的一条实测**：直接在本仓库跑它的 `audit`，得到 **417 条 finding（222 errors + 195 warnings，score `0/100`，exit 2）**；逐条核对后**没有一条是真实缺陷**，全部来自它不认识本仓库的目录与约定（`.nsh/` 与 `.scratch/` 生成目录、`src/**/tests.rs`、`#[cfg(all(test, target_os = "windows"))]`、`#[expect(unsafe_code, reason = "...")]`）。而本仓库当前是通过 `cargo clippy --locked --workspace --all-targets -- -D warnings` 的——**一个比它自己的 gate 更严的门禁**。
4. **唯一有实际收益且不重叠的是构建侧事实**：本机 `target/` 已 **30.0 GB**，而 `.github/workflows/windows.yml` **没有 Cargo 缓存步骤**。这两件事值得做，但都不需要装 skill，属于 CI / 工具链改动。
5. **最不该引入的三样**：`gate`（会让 worker 宣称「门禁通过」而 `nsh check` / `nsh test` 根本没跑）、`new` 与 `init`（改写 `Cargo.toml`、写 Linux `mold`/`lld`、写 Ubuntu CI）、`references/crate-stack.md`（推荐 `anomalyco/rune` GPU GUI 与 `thiserror 2`，前者与 NSH 冲突，后者与仓库现有 `thiserror 1.0.36` 版本不一致）。

---

## 二、ohmyrust 实际提供的内容与依赖要求

### 2.1 组成

| 组件 | 内容 | 规模 |
|---|---|---|
| `skills/ohmyrust/SKILL.md` | frontmatter（name/description）+ 命令路由表 + 「Non-Negotiable Engineering Floor」6 条铁律 | 41 行 |
| `references/` | `build-and-cache`、`fast-iteration`、`idiomatic-and-lints`、`agent-pitfalls`、`porting-to-rust`、`crate-stack`、`project-templates` | 7 篇，约 19 KB |
| `scripts/` | `ohmyrust.mjs`（调度）、`scaffold.mjs`、`doctor.mjs`、`init.mjs`、`audit.mjs`、`clean.mjs`、`gate.mjs` | 6 个，约 59 KB |
| `assets/` | `clippy.toml`、`lints.toml`、`deny.toml`、`justfile`、`ci.yml` | 5 份模板 |
| `bin/install.js` | 跨 agent 安装器，把 `skills/ohmyrust/` 拷到 Claude Code / Codex / Gemini / Cursor / **OpenCode（`~/.config/opencode/skills/`）** / 共享 `~/.agents/skills/`，或 `--project <repo>` 写进 `<repo>/.agents/skills/` | 1 个 |
| `.claude-plugin/` | Claude 插件市场清单 | 2 个 JSON |

**判定要点**：包里没有第二个 skill、没有 `references/` 之外的模块化知识库，因此「逐条评估」的对象只能是它的 14 个能力块（见第三节），而不是「多个 skill」。

### 2.2 版本与依赖要求

- **运行时**：Node.js ≥ 18（脚本零 npm 依赖）；`git`；`cargo` / `rustc`。
- **按能力另需**：`cargo-gc` / `cargo-steward`（README 标注 Rust **1.89+**）、`kache`（Rust **1.95+**）、nightly toolchain（`rustc_codegen_cranelift`、`miri`）、`mold` / `lld` + clang（Linux/macOS 链接器）、全局 npm 安装（`fast-anything`、`rust-anything`）、`cargo-nextest` / `bacon` / `cargo-deny` / `cargo-audit` / `cargo-machete` / `cargo-hakari` / `cargo-llvm-cov` / `cargo-mutants`。
- **不在依赖清单里**：PowerShell、NSH、`nsh check` / `nsh test`、Windows 提权与 `pktmon` 抓包链路、`App.test.tsx` TSX 夹具——即本仓库验收脚本真正在跑的东西。

---

## 三、逐条评估表（14 项）

| # | 能力块 | 结论 | 核心理由（一句话） | 建议处理 |
|---|---|---|---|---|
| 1 | `new` / `scaffold.mjs`（cli / lib / service / workspace / rune-gui） | **不适合** | 绿地脚手架；`rune-gui` 模板要求 `anomalyco/rune`，与 NSH 是替代关系 | 不引入 |
| 2 | `init.mjs`（追加 `[workspace.lints]`、写 `clippy.toml` / `deny.toml` / `justfile` / `.cargo/config.toml` / `.github/workflows/ci.yml`） | **不适合** | 会向已精心收敛的 `Cargo.toml` 追加更弱的 lint 集（`unsafe_code = "warn"` vs 现在的 `deny`），写 Linux `mold` 链接器与 Ubuntu CI | 严禁 `--apply` |
| 3 | `doctor.mjs`（工具探测 + `RUSTC_WRAPPER` 冲突 + 项目配置体检） | **部分适合** | `RUSTC_WRAPPER` 冲突检测对本仓库无用（无 `.cargo/config.toml`、无 wrapper）；但「项目缺 `clippy.toml` / 缺 `deny.toml`」的体检结论与现状吻合 | 只借结论，不装脚本 |
| 4 | `audit.mjs` 12 条静态规则 | **部分适合** | 实测 417 条 finding 中 0 条真实缺陷；12 条里只有 4 条（`UNPINNED_GIT_DEP`、`TOKIO_FULL_IN_LIB`、`SILENT_ERROR_DROP`、`BLOCKING_IN_ASYNC_FILE`）本仓库没有等价物，且当前 2 条 0 命中、2 条几乎全是误报 | 只把 4 条规则名并入清单，不装脚本 |
| 5 | `clean.mjs`（`./target` 体积统计 + `cargo-gc` / `cargo-steward` 压缩） | **适合（仅作为做法）** | 本机 `target/` 30.0 GB、多 worktree 并行编译，正好是它描述的失效场景；但 Windows CoW 前提未验证 | 补工具链治理工单，不装 skill |
| 6 | `gate.mjs`（audit → fmt → clippy → nextest/test → doctest → deny → machete） | **不适合** | 本仓库验收脚本的严格子集：不跑 `nsh check` / `nsh test`、不跑资料包与 Issue 脚本测试、不做零宽字符与文档链接检查，还用未安装的 `nextest` 与 `--all-features` | 不引入 |
| 7 | `references/build-and-cache.md` | **部分适合** | `Swatinem/rust-cache@v2` 正好补上 Windows CI 缺失的缓存；`mold` / `lld` 与 Windows MSVC 无关；`kache` / `cargo-steward` 未在 Windows 验证 | 只取 CI 缓存一条 |
| 8 | `references/fast-iteration.md` | **不适合** | `blaze` 明确不支持 Windows，`relax` 仅 Linux/macOS，`cranelift` 需 nightly；`nextest` / `bacon` 与本仓库 `cargo test --locked --lib` + `nsh test` 的工作流不接 | 不引入 |
| 9 | `references/idiomatic-and-lints.md` + `assets/clippy.toml` / `lints.toml` | **部分适合** | `max-fn-params-bools = 0` 经全量实测命中 95 处（71 处生产），已决定不启用；`allow-unwrap-in-tests` 反而会**放松**现有零 `unwrap` 纪律；`lints.toml` 已被 `[workspace.lints]` 覆盖且更弱 | 不启用 `max-fn-params-bools`（见 [评估](clippy-max-fn-params-bools.md)），其余不取 |
| 10 | `references/agent-pitfalls.md` | **适合（仅当改写）** | borrow-first、`let _ =` 丢弃可失败 I/O、`thiserror` / `anyhow` 分层、覆盖错误分支——5 条都是判断性纪律，与 `CODING_STANDARDS.md` 的定位一致 | 5 条并入 `CODING_STANDARDS.md` |
| 11 | `references/crate-stack.md` | **不适合** | `anomalyco/rune` 是 NSH 的替代方案；`axum` / `thiserror 2` 与仓库现状（`reqwest 0.13`、`thiserror 1.0.36`、无 `axum`）不一致，只制造换栈冲动 | 不引入 |
| 12 | `references/porting-to-rust.md`（`fast-anything` / `rust-anything`） | **不适合** | 本项目已是 Rust，没有待迁移的非 Rust 主体；两个工具都要全局 npm/cargo 安装 | 不引入 |
| 13 | `references/project-templates.md` | **不适合** | 全新项目 blueprint（CLI / lib / Axum service / workspace / rune GUI），与现存 workspace 无关 | 不引入 |
| 14 | `bin/install.js` | **不适合** | 默认写全局 `~/.config/opencode/skills/ohmyrust`，绕过本仓库 `.agents/skills/` + `skills-lock.json` 的版本锁定（`skills-lock.json` 当前未跟踪，见文首勘误）；`--project` 则新增第六个 skill 目录 | 不使用 |

**统计**：14 个能力块中，不适合 8 项、部分适合 4 项（`doctor`、`audit`、`build-and-cache`、`idiomatic-and-lints`）、适合 2 项（`clean` 的做法、`agent-pitfalls` 的纪律，且都只在改写后可用）；**可直接放进 `.agents/skills/` 的整包 skill 为 0 个**。

---

## 四、逐条评估依据

### 4.1 脚手架与改造：`new`、`init`、installer

- **`new`（`scaffold.mjs`）** 生成 `cli` / `lib` / `service` / `workspace` / `rune-gui` 五种骨架。本仓库 `Cargo.toml` 已是 `members = ["apps/desktop", "crates/*"]` 的 workspace（`core` 无 UI、`workbench` 共享 NSH UI、`agent` 游戏内代理、`proxy-protocol` 线格式），三个默认成员各自 `[lints] workspace = true`。骨架模板的 lint 只有 15 行零散条目（13 条 clippy），缺少本仓库按 `correctness` / `suspicious` / `pedantic` 组开启的矩阵：照抄进来等于把门禁降级。
- **`init.mjs` 是本次唯一需要明确「禁止执行」的脚本**，因为它对已存在项目是破坏性追加：
  1. 只有 `Cargo.toml` 里**没有** `[lints.*]` / `[workspace.lints]` 时才追加；本仓库根 `Cargo.toml` 有，因此会 `skip`。但这项检查只看被指向的那一个 `Cargo.toml`：在没有 lints 段的历史快照、实验 checkout 或新建子 crate 上执行，就会被写入 `unsafe_code = "warn"`、`missing_debug_implementations = "warn"`，与现有 `unsafe_code = "deny"`、`missing_docs = "warn"`、`unreachable_pub = "warn"` 冲突。
  2. 无条件写 `deny.toml`、`justfile`（若不存在），并 `.ohmyrust/project.json`。其中 `justfile` 的 `test` recipe 用了 POSIX `if [ -f src/lib.rs ] || grep -qE ...`，**在 Windows 上 `just test` 直接失败**（本仓库脚本约定是 PowerShell 7.2）。
  3. `--ci github` 写的是 `runs-on: ubuntu-latest` 的通用 CI；本仓库是 `windows-latest` + 安装 NSH 的专用工作流，多一个 Ubuntu job 只会在 `windows-sys` / `pktmon` / `nsh` 上红。
  4. `--linker mold|lld` 写 `.cargo/config.toml` 的 `linker = "clang"` + `-fuse-ld=...`，目标三元组默认取宿主，Windows MSVC 工具链下无效且可能直接断构建。
- **installer** 的默认目标是**全局目录**。本仓库的约定是「项目内 `.agents/skills/` 为唯一来源，上游同步的 skill 用 `skills-lock.json` 锁定 `source` / `commit` / `computedHash`」（目前只锁了 `nsh` 与 `nsh-design-guides`，`ui-review` 这类手写 skill 不入锁）。**2027-01-01 勘误：当前仓库未跟踪 `skills-lock.json`，上述锁文件陈述为评估当时情况，已过期。** 全局安装会让 worker 在本仓库里读到一份不受 `git` 管理、不受评审的规则副本。

### 4.2 体检与门禁：`doctor`、`audit`、`gate`、`clean`

**`doctor`** 的四类探测里，只有一类对本仓库有意义：

| 探测 | 本仓库实际 | 价值 |
|---|---|---|
| `RUSTC_WRAPPER` 冲突（env / 项目 / 家目录） | 无 `.cargo/config.toml`，无 wrapper | 无 |
| 工具安装矩阵（`kache`、`blaze`、`relax`、`mold`、`lld`、`nextest`、`bacon`…） | 几乎全缺，会输出一长串 `degraded` | 负（噪音） |
| 项目配置体检（`clippy.toml` / `deny.toml` / `justfile` / `rust-toolchain.toml` / `[lints]`） | 四缺三，唯一真结论是「缺 `clippy.toml` 与 `deny.toml`」 | 正（可手抄结论） |
| `tokio features=["full"]` in lib | 无（三个 crate 都按需裁剪 `io-util/net/rt/sync/time`） | 0 命中，等于验证现状 |

**`gate`** 与 `scripts/check-windows.ps1` 的差距是**单向的**：`gate` 做的，验收脚本都做且更严；验收脚本做的，`gate` 全缺。

| 检查项 | `check-windows.ps1` | `gate.mjs` |
|---|---|---|
| `cargo fmt --check` | ✅ | ✅ |
| `cargo clippy` | `--locked --workspace --all-targets -- -D warnings` | `--all-targets --all-features -- -D warnings`（无 `--locked`，多 `--all-features`） |
| Rust 单元测试 | `cargo test --locked --lib` | `cargo nextest run`（未安装时退化为 `cargo test`） |
| `nsh check` / `nsh test`（TSX 夹具 + 根组件） | ✅ | ❌ |
| 游戏资料包 / Issue 同步 / 子任务发布脚本离线测试 | ✅ | ❌ |
| 隔离夹具 `tests/.fixture` 的 `nsh check` + `nsh test` | ✅ | ❌ |
| 零宽字符、文档链接检查 | ✅（`check-static.ps1`） | ❌ |
| 静态审计 12 条规则 | ❌ | ✅（但见下） |

也就是说：worker 若照 `SKILL.md` 跑 `gate` 并宣称「门禁通过」，恰好跳过了本仓库主要缺陷来源——NSH 层与夹具层。这比不做更危险。

**`clean`** 是唯一在本机有硬需求的能力：主 worktree `target/` 30.0 GB，而 Orca 下同时存在 6 个 worktree（`C:\Users\tyc\code\Genshin-Go` 与 5 个 `orca/workspaces/...`），cargo 默认在每个 worktree 各建一份 `target/`。`cargo-gc`（单 worktree 压缩，README 称多提交循环最多省 92%）与 `cargo-steward`（多 worktree CoW 热启动）方向正确，但两者都要求 Rust ≥ 1.89（本机 1.100.1，满足），且 **`cargo-steward` 的 CoW 前提在 NTFS 上不成立**，Windows 实际收益必须在工单里实测，不能照抄文档。

#### 实测：`audit` 在本仓库的 417 条 finding

执行方式：`node skills/ohmyrust/scripts/ohmyrust.mjs audit --cwd <repo> --json`（只读，未写任何文件）。结果：`status=fail`，`score=0`，`files_scanned=195`，`errors=222`，`warnings=195`。

| 规则 | 总数 | `.nsh/`（生成） | `.scratch/` | `vendor/` | `src/**/tests.rs` 与 `tests/` | 其余自有代码 | 逐条核对结论 |
|---|---|---|---|---|---|---|---|
| `ALLOW_WITHOUT_REASON` | 124 | 62 | 0 | 0 | 62 | 0 | 100% 噪音：`.nsh/` 是 `nsh check` 的生成物，`tests/` 是夹具 |
| `PROD_PANIC_MACRO` | 101 | 0 | 4 | 2 | 71 | 24 | 其余 24 条全在 `#[cfg(all(test, target_os = "windows"))]` 模块与 `examples/` 夹具生成器里 |
| `UNDOCUMENTED_UNSAFE` | 58 | 0 | 0 | 1 | 0 | 57 | 全误判：仓库约定是 `#[expect(unsafe_code, reason = "...")]`（如 `crates/agent/src/live/memory.rs:152`），由 `allow_attributes_without_reason` 兜底，规则只认 `// SAFETY:` |
| `RAW_BOOL_PARAM` | 40 | 0 | 4 | 2 | 1 | 33 | 真实存在，但属于本仓库未采纳的风格选择（未设 `max-fn-params-bools`） |
| `PROD_UNWRAP` | 32 | 0 | 15 | 17 | 0 | 0 | 自有代码 0 命中；`unwrap_used = "deny"` 已机械拦截 |
| `SILENT_ERROR_DROP` | 31 | 0 | 0 | 0 | 7 | 24 | 24 条是 `Drop` 里的 `let _ = fs::remove_file(...)` / `CloseHandle(...)` 与「数据库已写成功后的 best-effort `rename`」（`plugins/state.rs:81`），均为有意为之 |
| `CLONE_DENSITY` | 29 | 0 | 0 | 0 | 3 | 26 | 纯启发式（单文件 `.clone()` ≥ 8 次），无定位能力 |
| `BLOCKING_IN_ASYNC_FILE` | 2 | 0 | 0 | 0 | 0 | 2 | 2 条都在 `crates/workbench/src/accounts.rs` 的测试模块内（该规则按「文件含 `async fn`」判定，不按函数） |
| `UNPINNED_GIT_DEP` | 0 | 0 | 0 | 0 | 0 | 0 | 现状：`uigf-mihoyo` 已 pin `rev`，规则 0 命中 |
| `TOKIO_FULL_IN_LIB` | 0 | 0 | 0 | 0 | 0 | 0 | 现状：三个 lib 都按需裁剪特性，规则 0 命中 |

**三条结构性不匹配（无法靠 `--exclude` 或 waiver 消掉）**：

1. **测试判定只认 `tests/` 目录与 `_test.rs` 后缀**，本仓库约定是 `src/**/tests.rs`（12 个文件）与 `#[cfg(test)] mod tests`，因此测试代码被判为生产代码。
2. **`cfg(test)` 只认 `^#\[cfg\(test\)\]` 精确写法**，本仓库有 **27 处** `#[cfg(all(test, target_os = "windows"))]`（Windows 专属代码的常见写法），全部漏判。
3. **`unsafe` 文档约定只认 `// SAFETY:`**，本仓库用 `#[expect(..., reason = "...")]`，且 `unsafe_code = "deny"` 意味着每一处 `unsafe` 都必须带 `reason`——比 `// SAFETY:` 注释更严格，却被判为缺失。

结论：`audit` 的规则集本身不算错，但它为「`.nsh/` 不存在、测试放 `tests/`、`unsafe` 用 `// SAFETY:`」的仓库标定。对本仓库，它的 `score` 与 `exit 2` 既不反映质量也不可作为门禁，只能当作「4 条规则的清单来源」。

### 4.3 七篇 reference 的定位

- **`agent-pitfalls.md`（唯一值得吸收）**：五条纪律——borrow-first（参数收 `&str` / `&[T]` 而非 `String` / `Vec<T>`）、禁止在 `async fn` 里做阻塞 I/O、库用 `thiserror` / 应用用 `anyhow` 并带 `context`、禁止 `Box<dyn Error>` 出现在公开 API、错误分支与状态机要有针对性测试。这些是 `CODING_STANDARDS.md`（明确只收「编译器与 Clippy 无法替代的判断性标准」）的合适内容，且与现有三条（最小可见性、文档首句、状态与参数内聚）互补、不重复。
- **`idiomatic-and-lints.md`**：`clippy.toml` 的 `max-fn-params-bools = 0` 对应本仓库 33 处 raw bool 形参，是唯一真缺口。但它的 `allow-unwrap-in-tests` / `allow-expect-in-tests` 必须**反向拒绝**：本仓库 `crates/` 与 `apps/` 下 `.unwrap()` 与 `.expect(` 的实际出现次数均为 **0**（`unwrap_used = "deny"` 被完整执行，测试也不例外），加上这两个键等于主动放松纪律。其余条目已被 `[workspace.lints]` 覆盖，且 `lints.toml` 的 `unsafe_code = "warn"`、`todo = "warn"` 与现有配置等价或更弱。
- **`build-and-cache.md`**：只有 `Swatinem/rust-cache@v2` 适用（且必须放在 `dtolnay/rust-toolchain` 之后）。`kache`（单一 `RUSTC_WRAPPER`）与 `cargo-steward` 的「多 worktree 热启动」概念与 Orca 多 worker 场景吻合，但 Windows 收益未验证；`mold` / `lld` 是 Linux/macOS 链接器，与 MSVC 无关。
- **`crate-stack.md`**：**唯一一处必须点名否决的推荐**是 `anomalyco/rune`（`rune-kit`，Metal/`wgpu` GPU GUI）。本仓库 UI 是 NSH（`nsh_core`、`button()`、`AdaptiveColor` 常量与 `nsh.json` 根注册），换 GUI 框架等于重写 `crates/workbench`。同时 `thiserror 2` 与仓库 `thiserror 1.0.36`、`axum` 与仓库「无 HTTP server、只有 `reqwest 0.13` 客户端」都不一致。
- **`fast-iteration.md`**：`blaze` 明确不支持 Windows（正文自述「macOS Apple Silicon、Linux x86_64/ARM64，no Windows」），`relax` 仅 Linux/macOS，`cargo-nextest` 本机未安装。该篇所有工具都会让 `doctor` 长期处于 `degraded`，并在 `gate` 里引入一条本仓库不认的测试路径。
- **`porting-to-rust.md` / `project-templates.md`**：面向「把 Python/JS/Go 移植成 Rust」与「新建项目」。本项目唯一非 Rust 资产是 TSX 测试夹具（`App.test.tsx`）与 PowerShell 脚本，都不在移植目标语言列表里；模板则与现存三层 workspace 无关。

---

## 五、与现有 skill、规范的定位关系

| 现有资产 | ohmyrust 对应物 | 判定 |
|---|---|---|
| `.agents/skills/nsh/`（含 `references/tooling.md`、`rust.md`、`rust-testing.md`） | `fast-iteration.md`、`project-templates.md` | **冲突 + 弱重叠**：NSH 的 `nsh check` / `nsh test` / `nsh run` 才是本仓库真实循环；ohmyrust 的 `cargo nextest` / `bacon` / `blaze` 是另一套，且不支持本平台 |
| `.agents/skills/nsh-design-guides/` | `crate-stack.md` 的 GUI 段 | **冲突**：`rune` 与 NSH 互斥 |
| `.agents/skills/ui-review/` | 无 | **无重叠**：一个管视觉与交互，一个管 Rust 工程卫生 |
| `.agents/skills/genshin-go-workflow/` | 无 | **无重叠** |
| `.agents/skills/game-offset-refresh/` | 无 | **无重叠** |
| `CODING_STANDARDS.md`（判断性标准：最小可见性、文档风格、状态内聚、测试隔离） | `agent-pitfalls.md`、`idiomatic-and-lints.md` 的非机械部分 | **正互补**：可增补 5 条，不改写既有条目 |
| 根 `Cargo.toml` `[workspace.lints]`（`correctness`/`suspicious` deny、`pedantic` warn、`unwrap_used` deny、`allow_attributes_without_reason`） | `assets/lints.toml` | **重复且更弱**：大部分已被分组 lint 覆盖，新增价值只剩 `await_holding_lock = "deny"`；`unsafe_code` 反而是从 deny 降到 warn |
| `scripts/check-windows.ps1` + `check-static.ps1` | `gate.mjs` + `audit.mjs` | **子集**：gate 是验收脚本的弱化版；audit 是唯一补充，但误报率 100% |
| `AGENTS.md`「验证」章节 | `SKILL.md` 的 gate / doctor | **权威冲突**：`AGENTS.md` 已指定 `check-windows.ps1` 为唯一全量入口，不得出现第二个「门禁通过」定义 |
| `.github/workflows/windows.yml` | `references/build-and-cache.md` 的 CI 段 | **正互补（唯一）**：现无缓存步骤 |
| `skills-lock.json`（v2：`source`/`commit`/`computedHash`；当前仓库未跟踪，见文首勘误） | `bin/install.js` 的全局安装 | **冲突**：全局拷贝不受项目内 `.agents/skills/` 约束 |

---

## 六、推荐落地顺序（1–3 项，均不进 `.agents/skills/`）

### 优先 1（唯一有硬收益）：`./target` 与多 worktree 构建缓存治理 —— 走工具链工单，不进 skill

- **事实依据**：主 worktree `target/` 30.0 GB；Orca 下同时存在 6 个 worktree，每个都有独立 `target/`；`check-windows.ps1` 一次全量要跑 clippy + `cargo test --lib` + `nsh check` + `nsh test`。
- **落地形式**：**不安装 ohmyrust**。在后续工具链工单里评估 `cargo-gc`（单仓库压缩）或 `cargo-steward`（多 worktree），先在 Windows 上实测压缩率与是否破坏增量编译，再把结论写成 `AGENTS.md` 验证章节的一条命令（例如「长跑前 `cargo gc --unused`」）。
- **为什么不放进 skill**：这是一条命令级约定，属于 `AGENTS.md` 的验证章节；写进 skill 只会让 worker 每次加载一份与平台强相关的工具说明。
- **worker 怎么用**：`AGENTS.md` 增一句即可被所有 worker 读到，无需额外加载步骤。

### 优先 2：CI 缓存 —— 一次工作流改动

- **事实依据**：`.github/workflows/windows.yml` 只有 `checkout` → `rustup component add clippy rustfmt` → 安装 NSH → `check-windows.ps1`，**没有任何 Cargo 缓存**；`windows-latest` 每次全量编译。
- **落地形式**：在该工作流 `Install Rust checks` 之后加 `Swatinem/rust-cache@v2`（`build-and-cache.md` 明确要求放在 toolchain 步骤之后）。
- **注意**：这是 CI 改动、不是 skill 引入，且必须另开 PR 验证缓存命中率，不并入本次文档提交。

### 优先 3：把 4 条规则 + 5 条纪律并入现有文档 / 静态脚本

| 来源 | 内容 | 落到哪 | 理由 |
|---|---|---|---|
| `audit` 的 `UNPINNED_GIT_DEP`、`TOKIO_FULL_IN_LIB`、`SILENT_ERROR_DROP`、`BLOCKING_IN_ASYNC_FILE` | 4 条规则名与判定口径 | `CODING_STANDARDS.md` 的「Rust 模块与接口」或后续 `check-static.ps1` 守卫 | 本仓库无等价物；后两条当前几乎全为误报，更适合作为人评审时的提问（「这个 `let _ =` 是 Drop 清理还是数据丢失路径？」「这个文件里的 `std::fs` 在 `async fn` 里吗？」），而不是正则门禁 |
| `agent-pitfalls.md` 的 5 条 | borrow-first、async 内不阻塞、`thiserror`/`anyhow` 分层、禁 `Box<dyn Error>` 公开 API、错误分支测试 | `CODING_STANDARDS.md`「Rust 模块与接口」新增小节 | 属于「clippy 无法替代的判断性标准」，与该文件定位完全一致 |
| `assets/clippy.toml` 的 1 个键 | `max-fn-params-bools = 0` | 2026-12-25 完成全量评估后决定**不启用**：实测 95 处 / 54 个文件（71 处生产代码），见 [clippy-max-fn-params-bools.md](clippy-max-fn-params-bools.md)；不新建根 `clippy.toml`，**不要**同时抄 `allow-unwrap-in-tests` / `allow-expect-in-tests` | 全量实测显示绝大多数为单 bool setter/开关/谓词，默认阈值 3 已覆盖多 bool 超限；保持现状 |

- **worker 怎么用**：`CODING_STANDARDS.md` 在 `code-review` 阶段被读取（`AGENTS.md` 已指定）；`clippy.toml` 由编译器自动生效，无需任何 skill 加载。

### 为什么 0 个 skill 直放 `.agents/skills/`

1. **没有可独立成篇的方法论**：唯一像方法论的是 `agent-pitfalls.md`（2.4 KB，5 条），体量不足以支撑一个 skill 目录，并入 `CODING_STANDARDS.md` 的阅读成本更低。
2. **脚本与门禁全部与现有验收脚本冲突**：装进来就等于给 worker 两个互相矛盾的「完成定义」，而 `AGENTS.md` 的优先级规则会让 worker 在二者间反复判断。
3. **平台与约定错位**：Windows + NSH + 生成目录 + `#[expect(reason)]` 四个前提它一个都不满足，要改到可用等于重写；重写后的产物已经不是 ohmyrust。

---

## 七、明确不引入清单

| 不引入项 | 一句话理由 |
|---|---|
| 整包 `skills/ohmyrust/`（含 6 个脚本） | 第二套更弱的门禁 + 全平台/全场景说明，稀释 `AGENTS.md`、`CODING_STANDARDS.md` 的指令优先级 |
| `new` / `scaffold.mjs`（含 `rune-gui`） | 绿地脚手架；`rune` 与 NSH 互斥 |
| `init.mjs`（任何 `--apply`） | 会追加更弱 lint、写 POSIX `justfile`、写 Ubuntu CI 与 Linux 链接器 |
| `gate.mjs` | 跳过 `nsh check` / `nsh test` / 夹具测试 / 零宽与链接检查，却仍报 `pass` |
| `clean.mjs` 作为 skill 能力 | 做法保留（优先 1），脚本不装；`target` 统计用 PowerShell 一行即可 |
| `doctor.mjs` | 20 个可选工具探测在本机几乎全缺，长期 `degraded` 噪音 |
| `bin/install.js` | 全局安装绕过仓库 `.agents/skills/` 与评审（原文所述 `skills-lock.json` 当前未跟踪） |
| `references/crate-stack.md` | `anomalyco/rune` 与 NSH 冲突；`thiserror 2` / `axum` 与仓库现状不一致 |
| `references/fast-iteration.md` | `blaze` 不支持 Windows，`relax` 仅 Linux/macOS，`cranelift` 需 nightly |
| `references/porting-to-rust.md`（`fast-anything` / `rust-anything`） | 已是 Rust 项目；且需全局 npm 安装 |
| `references/project-templates.md` | 全新项目模板 |
| `references/build-and-cache.md` 的 `kache` / `mold` / `lld` / `cargo-hakari` 段 | 单一 `RUSTC_WRAPPER` 场景不存在；链接器不适用于 MSVC；4 个 crate 的 workspace 不需要 feature 统一化 |
| `assets/ci.yml` | `ubuntu-latest` 通用 CI，与 Windows + NSH 验收链不符 |
| `assets/justfile` | POSIX shell 语法，Windows 上不可用；本仓库脚本约定是 `scripts/*.ps1` |
| `assets/lints.toml` 整份 | 已被 `[workspace.lints]` 覆盖且更弱（`unsafe_code` 由 deny 退化为 warn） |

**统一理由三条**：① 本仓库已有**更严**的机械门禁（`[workspace.lints]` + `clippy -D warnings` + 两条 PowerShell 脚本）；② 它的一切能力默认「绿地 + Linux/macOS + Web 生态工具链」，与「Windows 桌面 + NSH + 多层 worktree」错位；③ 多 agent 并行改代码时，**唯一权威的完成定义**比「多一套可选门禁」更值钱。

---

## 八、再评估触发条件

满足以下任一条件时，可重新评估本报告结论（尤其 `audit` 与 `build-and-cache`）：

1. 上游把测试豁免改为识别 `src/**/tests.rs`、`#[cfg(all(test, ...))]`、`#[expect(..., reason = "...")]`，并默认跳过 `.nsh` / `.scratch` / `vendor`；
2. 上游明确支持 Windows（`cargo-steward` 的 Windows 后端、`gate` 增加 `nsh` 步骤）；
3. 本仓库新增非 Rust 主体并确有移植需求（届时 `porting-to-rust.md` 才有意义）；
4. 本仓库决定改用 `cargo-nextest` 或统一 `clippy.toml` 时，`idiomatic-and-lints.md` 的对应段落可直接参考。

**许可与合规**：ohmyrust 为 MIT，允许摘录改写（保留版权声明即可）。本报告建议的所有落地项都是「按本项目口径重写」，不复制其脚本与 assets 原文。
