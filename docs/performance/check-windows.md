# check-windows.ps1 门禁耗时优化（#286）

本文件记录 `scripts/check-windows.ps1` 的阶段耗时增强、`-Changed` 增量模式、夹具编译缓存复用，以及
`sccache` / `lld-link` / `cargo-nextest` 的评估与落地结论。测量环境与 [build-config.md](build-config.md)
一致：i5-13600KF（20 逻辑核）/ 64 GB / Windows 11 10.0.26300，`rustc`/`cargo 1.100.1`，
`nsh 0.10.1`，仓库根 `.cargo/config.toml` 保持 `jobs = 10`、`debug = 1`。

## 阶段耗时与汇总

`check-windows.ps1` 现在为每个实际执行的阶段计时，并在结尾（成功、失败或提前返回时）打印
「阶段耗时汇总」：静态检查（含 `check-architecture.ps1` C1–C8、`check-seams.ps1` C9、`check-dead-code.ps1` 与类型快照校验）、
Rust Clippy、Rust 单元测试、各脚本离线自测、NSH 根项目 `nsh check` / `nsh test`、NSH 隔离夹具
`nsh check` / `nsh test`，以及独立串行的 NSH 隐藏 Windows 阶段（根/夹具 `.windows/*.test.tsx`
逐文件隔离运行 `nsh test --target windows`）都单独列一行。并行 NSH 模式由子进程通过内部标记把根项目
与隔离夹具各自的 `nsh check` / `nsh test` 耗时回传给父进程汇总，日志回放时隐藏内部标记；隐藏 Windows
阶段始终在根/夹具常规阶段之后串行执行，避免真实窗口互抢焦点。

## `-Changed` 增量模式

不传 `-Changed` 时行为保持显式全量，供本地合并与 CI（`.github/workflows/windows.yml`）使用。
`-Changed` 基于 `git diff` 识别改动面，无法识别时安全回退全量：

| 改动面 | 判定规则（全部改动文件都满足） | 运行阶段 |
| --- | --- | --- |
| 纯文档 / 脚本 | `*.md`，或 `docs/`、`scripts/` 下任意文件 | 静态检查 + 全部脚本离线自测（含文案规则与范围分类自测） |
| 纯 `ui/` TSX | `ui/` 下 `.ts` / `.tsx` | 静态检查 + NSH 根项目与隔离夹具阶段；跳过 Rust Clippy / 单元测试与脚本自测 |
| Rust / Cargo / 夹具 / 未知 | 只要出现不满足上两类之一即命中，包括 `crates/`、`apps/`、`Cargo.toml`/`Cargo.lock`、`App.tsx`、`tests/.fixture/`、`.github/`、文档与 `ui/` 混合等 | 安全回退完整全量 |

- 基线默认优先 `origin/main`，不存在时使用 `HEAD`，可用 `-BaseRef <ref>` 显式指定；工作树已暂存、
  未暂存与未跟踪文件改动始终计入。
- `-PlanOnly` 与 `-Changed` 同用只打印识别到的改动文件清单、范围与将运行阶段，不执行构建或测试。
- `-SelfTest` 运行范围分类离线用例（文档、脚本、`ui/`、Rust、Cargo、混合、根 `App.tsx`、夹具、
  隐藏 `.windows`、拆分根测试、工作流、无改动）。`-OnlyWindowsTests` 仅运行隐藏 Windows 串行阶段
  做定向验证，不能与 `-Fast`/`-OnlyNsh`/`-Changed`/`-PlanOnly`/`-Filter` 同用。
- `-Changed` 与 `-Fast`、`-OnlyNsh` 互斥；`-BaseRef`、`-PlanOnly` 只能配合 `-Changed` 使用。

## 编译缓存复用：根项目与 `tests/.fixture`

问题：`tests/.fixture` 是独立 Cargo workspace，默认各自维护 `target/` 与 `tests/.fixture/target/`，
隔离夹具会再次编译共享依赖；两次冷工作区构建后本机 `target/` 为 14.98 GiB、
`tests/.fixture/target/` 为 10.53 GiB。

结论：**在安全条件内复用根项目 `target/`**（默认并行与 `-SerialNsh` 串行均适用）：

- 仅当未设置 `CARGO_TARGET_DIR` 且 `tests/.fixture/target/` 尚不存在（全新工作区或一直走
  复用的工作区）时，脚本在隔离夹具阶段把 `CARGO_TARGET_DIR` 指向根项目 `target/`，结束后
  恢复；阶段汇总带「复用根项目 target/ 编译缓存」备注。
- 一旦 `tests/.fixture/target/` 已存在（例如已有热缓存的工作区、或冷启动并行时曾各自编译），继续
  沿用独立 `target/`，不破坏已有热缓存与旧工具链路径。
- 默认并行 NSH 模式下，若满足上述安全条件则夹具子进程同样复用根项目 `target/`：两段的
  Cargo 构建由构建目录锁自然协调，NSH 测试运行仍并行推进；不满足时各自保持独立 `target/`
  并发推进，避免争用同一 Cargo 构建目录锁。`tests/.fixture/target/` 仍被 `.gitignore` 忽略，
  `scripts/target-usage.ps1` 与 `scripts/clean-targets.ps1` 的既有清理对象不变。

实测（同一次冷工作区构建后，在临时隔离目录内删除 `tests/.fixture/target/` 并仅对夹具阶段
设置共享 `CARGO_TARGET_DIR`）：

| 夹具阶段（冷） | 独立 `target/` | 复用根项目 `target/` | 变化 |
| --- | ---: | ---: | ---: |
| `nsh check` | 148.1 s | 121.3 s | −26.8 s |
| `nsh test` | 652.1 s | 524.7 s | −127.4 s |
| 合计 | 800.2 s | 646.0 s | **−154.2 s（−19.3%）** |

复用后 `tests/.fixture/target/` 不会被创建，夹具产物写入根项目 `target/`；在临时工作区用新版
脚本执行 `-OnlyNsh` 验证通过（热态 `nsh check` 2.5 s / `nsh test` 68.4 s，与独立热缓存
3.0 s / 61.1 s 同一量级）。复用只节省跨 workspace 可共享的编译单元；`genshin-go-workbench`
的 `fixture` feature 组合与 NSH 生成的独立 runner 仍需各自编译，因此不能消除全部重复编译。

未采用的方案：

- 始终共享同一 `target/`：会打破已有独立热缓存，且 `-ParallelNsh` 两个构建进程会在构建目录锁上
  串行等待，失去并行意义。
- `sccache` 作为默认跨 workspace 缓存：见下节，空缓存首跑更慢且需关闭增量编译，保留为显式选项。

## 夹具用例拆分「快速冒烟集」评估

结论：**不落地 `-Smoke` 开关**，维护成本高于收益。

- `tests/.fixture` 的 headless `nsh test` 实际运行 7 个顶层测试文件共 101 个用例，其中
  `App.test.tsx` 一个文件就有 72 个用例、2258 行；其余为 `capture.test.ts`、`plugins-launch.test.ts`
  与若干 `tsx-*.test.tsx`。冷编译占夹具阶段大头（见上表），拆分只缩短用例执行时间，不减少编译。
- `nsh test --filter` 只按用例名子串过滤，且同时过滤 Rust `cargo test`；要稳定划分冒烟集需要在
  `App.test.tsx` 内拆文件、抽共享辅助并给用例命名建立约定，改动面大且容易随页面迭代漂移。
- 热态夹具 101 个用例耗时 59.1 s，主要来自固定等待用例（如 `Capture.test.ts` 超时场景 15.1 s、
  游玩时间确认 7.4 s / 5.5 s），这些恰是跨进程/UI 回归的高价值场景，不适合默认跳过。
- 若后续确实需要更快反馈，优先按测试文件拆分独立文件或利用已有 `nsh test <file> --filter` 手工
  运行单文件，而不是在门禁中维护第二套冒烟清单。

## 本地工具链检测与降级

脚本启动时探测并打印 `sccache`、`lld-link`、`rust-lld`、`cargo-nextest` 的路径或「未安装」；
所有工具缺失时默认路径与现有 scripts / `.github/workflows/windows.yml` 完全不变。

| 工具 | 本机状态 | 官方途径验证 | 实测结论与落地 |
| --- | --- | --- | --- |
| `sccache` | 未安装 | 下载官方 v0.23.0 x64 Windows zip 并校验 SHA-256，仅在临时目录使用 | 小 crate 冷缓存首跑 5.6 s（0/12 命中）比基线 4.6 s 慢；共享缓存后换新 `target/` 4.0 s（9/12 命中，75%），仅与基线持平略快。与 [sccache.md](sccache.md) 的 #167 全量评估一致（空缓存慢 25–78%，换新工作区仅省 8–31%）。**默认不启用**；`check-windows.ps1 -UseSccache` 显式开启（未安装时报错提示安装），不写仓库全局配置，`with-sccache.ps1` 保留。 |
| `lld-link` | 已安装：`C:\Program Files\LLVM\bin\lld-link.exe`；`rust-lld` 位于 rustup sysroot | 直接验证可用 | 切换 Cargo 链接器（`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER`）会改变 Cargo 指纹，迫使既有 `target/` 的依赖全量重编译（临时工作区实测 5m31s），而默认链接器下改动 runner 的编译+链接仅 3.6 s；收益不足以抵消热缓存重建与 CI 无该工具风险。**不自动启用、不写 `.cargo/config.toml`**，仅检测展示。 |
| `cargo-nextest` | 未安装 | 下载官方 0.9.154 x64 Windows zip 并校验 SHA-256，仅在临时目录使用 | 热 target 下 `cargo nextest run --locked --lib` 总耗时 18.3 s（其中 698 个测试执行 16.1 s），默认 `cargo test --locked --lib` 仅 7.4 s；Windows 上逐测试进程启动开销更大。**不启用**，脚本继续使用 `cargo test --locked --lib`，仅在启动时探测展示。 |

优雅降级验证口径：

- 本机默认路径已覆盖 `sccache` / `cargo-nextest` 缺失（脚本正常通过 `cargo test`，无报错）。
- 显式 `-UseSccache` 在未安装机器上明确失败并给出文档路径，不会静默跳过或污染环境；启用时脚本
  保存并在 `finally` 恢复 `RUSTC_WRAPPER` 与 `CARGO_INCREMENTAL`。
- 任何机器都可执行 `./scripts/check-windows.ps1 -Changed -PlanOnly` 检查改动面而不触发构建；
  CI 不传 `-Changed` 保持原全量命令。

## 优化前后耗时对比

基线工作区热 target（初始 commit `3e46f7b`，仅增加计时后的同工作区全量运行）：

| 阶段 | 耗时 |
| --- | ---: |
| 静态检查（含 `nsh check`） | 13.1 s |
| Rust Clippy | 1.1 s |
| Rust 单元测试 | 7.4 s |
| 全部脚本离线自测 | 2.3 s |
| NSH 根项目 `nsh check` | 3.0 s |
| NSH 根项目 `nsh test`（52 用例） | 36.9 s |
| NSH 隔离夹具 `nsh check` | 3.0 s |
| NSH 隔离夹具 `nsh test`（101 用例） | 61.1 s |
| **总计（墙钟）** | **128.4 s（2m08.4s）** |

同一工作区热 target 的 `-Changed` 增量实测：

| 场景 | 运行阶段 | 耗时 | 对比热全量 |
| --- | --- | ---: | ---: |
| 纯文档/脚本改动（`./scripts/check-windows.ps1 -Changed`） | 静态检查 13.9–15.3 s + 脚本离线自测 2.0 s | **16.9–18.6 s（墙钟，两次实测）** | −109.8～−111.5 s（约 −86%～−87%） |
| 纯 `ui/` TSX 改动（`./scripts/check-windows.ps1 -Changed -BaseRef HEAD`） | 静态检查 11.9 s、根项目 `nsh check` 2.3 s / `nsh test` 36.0 s、夹具 `nsh check` 2.4 s / `nsh test` 62.5 s | **115.6 s（墙钟）** | −12.8 s（约 −10%）；冷编译场景可再跳过冷基线中 Rust Clippy 31.7 s + 单元测试 2m00.6s + 脚本自测 1.9 s，约省 2.5 分钟 |

`-Changed` 的安全回退也已实测：在分支已提交文档/脚本改动的基础上临时追加一处 `ui/` 改动，
默认以 `origin/main` 为基线识别为「文档/脚本与 ui/ 混合改动」，自动回退完整全量（134.2 s 通过）；
`-SelfTest` 覆盖各改动面分类，`-PlanOnly` 可在不触发构建的情况下核对计划。

全新临时 worktree 冷编译（基线提交 `b910bb5` 的串行全量 `./scripts/check-windows.ps1`，独立
空 `target/`）：

| 阶段 | 冷基线耗时 |
| --- | ---: |
| 静态检查（含 `nsh check`） | 3m39.8s |
| Rust Clippy | 31.7 s |
| Rust 单元测试 | 2m00.6s |
| 全部脚本离线自测 | 1.9 s |
| NSH 根项目 `nsh check` | 3.4 s |
| NSH 根项目 `nsh test`（52 用例） | 10m17.6s |
| NSH 隔离夹具 `nsh check` | 2m28.1s |
| NSH 隔离夹具 `nsh test`（101 用例） | 10m52.1s |
| **总计（墙钟）** | **29m55.8s** |

优化后在全新临时 worktree（提交 `6e0652e`）执行同一串行全量命令（隔离夹具按新规则复用根
`target/`）：

| 阶段 | 冷基线 | 优化后 | 变化 |
| --- | ---: | ---: | ---: |
| 静态检查（含 `nsh check`） | 3m39.8s | 2m36.0s | −1m03.8s（含机器波动） |
| Rust Clippy | 31.7 s | 22.4 s | −9.3 s |
| Rust 单元测试 | 2m00.6s | 1m28.9s | −31.7 s |
| 全部脚本离线自测 | 1.9 s | 2.0 s | 基本持平 |
| NSH 根项目 `nsh check` | 3.4 s | 3.2 s | 基本持平 |
| NSH 根项目 `nsh test`（52 用例） | 10m17.6s | 9m26.9s | −50.7 s（含机器波动） |
| NSH 隔离夹具 `nsh check` | 2m28.1s | 1m51.0s | −37.1 s，复用根 `target/` |
| NSH 隔离夹具 `nsh test`（101 用例） | 10m52.1s | 8m03.9s | −2m48.2s，复用根 `target/` |
| **总计（墙钟）** | **29m55.8s** | **23m54.9s** | **−6m0.9s（约 −20.1%）** |

冷编译两次测量存在机器负载/缓存波动（非夹具阶段也整体偏快），因此另以同一冷工作区内的控制变量
实验（上节夹具复用表，同一次构建的根 `target/`、仅删除夹具独立 `target/`）确认复用本身贡献
−154.2 s（夹具阶段 −19.3%）。优化后对当前 `lancetfish` 热工作区执行显式全量验收也通过
（墙钟 187.5 s；本次运行受系统盘缓存波动影响，fixture 阶段出现约 14 s 级重建，但退出码 0，
全部阶段通过）。热 target 的主要耗时始终是 NSH 两段测试本身；冷工作区若允许两段 NSH 并行，
可用既有 `-ParallelNsh` 进一步把两段合并为单段墙钟（各用独立 `target/`，不会触发构建锁争用）。

## 用法速查

```powershell
# 开发中快检（Rust Clippy + cargo test --lib）
./scripts/check-windows.ps1 -Fast

# 按改动面分级（纯文档/脚本或纯 ui/ TSX 时自动缩小范围）
./scripts/check-windows.ps1 -Changed
./scripts/check-windows.ps1 -Changed -PlanOnly
./scripts/check-windows.ps1 -Changed -BaseRef origin/main

# 强制串行运行 NSH 两段（默认已并行；-ParallelNsh 保留为兼容显式开关）
./scripts/check-windows.ps1 -OnlyNsh -SerialNsh

# 显式启用可选工具（仅在有需要且已安装时）
./scripts/check-windows.ps1 -UseSccache
./scripts/with-sccache.ps1 clippy -p genshin-go-workbench --all-targets

# 合并前全量（默认模式，CI 使用同一命令；默认并行 NSH，-SerialNsh 可回退）
./scripts/check-windows.ps1
```

## 2026-12-27 隔离夹具时序修复与默认并行 NSH（效率复盘 C）

修复前通宵队列记录（同仓库与机器，基线 `66e507f`）：

- 首次完整门禁（`full305`）13m18.5s，隔离夹具 `nsh test` 失败 5 项：`capture.test.ts`、`plugins-launch.test.ts`、
  `tsx-home-redesign.test.tsx`、`tsx-inventory.test.tsx`、`tsx-profile.test.tsx`，集中在页面/扫码/筛选等待时序；
  同代码二跑（`full305b`）120/120 通过，热目标全量墙钟 5m35.8s（根项目 `nsh test` 2m44.3s、夹具 `nsh test` 1m53.6s，
  两者串行合计 4m37.9s）。
- 根因：测试在异步原生桥接调用或重开壳后立即断言（页面订阅/弹窗/回归状态尚未来得及送达）、
  `dismissLaunchToast` 固定 80ms 轮询、`closeNotificationCenter` 固定等待 500ms、扫码等待只给 5s
  （夹具二维码轮询 2s + 签到 1s 及负载余量不足）、`tsx-profile` 的筛选等待条件在操作前已成立导致假阳性、
  并行引擎冷启动首个绘制在 5s 超时。另将二维码/库存/档案相关等待全部改为条件驱动并隔离打开超时重试。

修复内容：

- 新增 `tests/.fixture/ui-test-helpers.ts` 统一公共等待辅助：`waitForText`/`waitForGone`/`waitForChecked`/
  `waitForBackground`/`pressWhenReady` 条件等待，`confirmDirectory` 等待确认按钮可用与启动按钮就绪，
  `openNotificationCenter`/`closeNotificationCenter` 改为 Escape 后等待面板消失、`dismissLaunchToast` 等待气泡出现并消失，
  各页面打开辅助等待标题/加载结束；不再使用固定 500ms/80ms/150ms sleep。
- 5 个夹具测试均改用上述条件等待（保留并在关键处增强断言：启动计数、关闭计数、注入顺序、筛选结果、
  预设编辑与穿戴回执）；`tsx-profile` 选择器过滤等待改为等待目标条目消失后再断言；`tsx-inventory` 增加
  `ProfileApp` 首帧 `ETIMEDOUT` 重试一次（不改断言）。
- 根/夹具 `App.test.tsx` 的 `closeNotificationCenter`/`closeReceipts` 同步去掉固定 500ms 等待，并把根组件测试
  `openAccountSpaces` 改为等待账号页标题与加载结束、等待 UID 输入/空间面板出现后再操作（并行负载下
  消除切页后立即点开关的时序竞态）；夹具 `nsh test` 热态从 1m53.6s 降至约 1m27–1m52s（含机器波动，120/120 各轮通过）。
- `check-windows.ps1` 默认在未传 `-Filter` 且未传 `-SerialNsh` 时并行运行根项目与隔离夹具 NSH 阶段；
  `-SerialNsh` 强制串行，`-ParallelNsh` 保留为兼容显式开关。并行夹具在 `tests/.fixture/target/` 不存在且
  未设置 `CARGO_TARGET_DIR` 时复用根项目 `target/` 编译缓存（由 Cargo 构建锁协调，不重复占用磁盘），
  已有独立 `target/` 时仍各自独立；隔离 APPDATA、临时数据目录、工作目录、日志与回环 HTTP 夹具不变。

实测（同一 worktree，热目标，2026-12-27）：

| 场景 | 轮次 | 墙钟/夹具耗时 | 结果 |
| --- | --- | ---: | --- |
| 夹具 `nsh test`（单独，修复后） | 1 | 1m27s | 120/120 通过 |
| `-OnlyNsh` 默认并行 | 3 | 2m09.5s / 2m59.2s / 2m36.6s（平均 2m35.1s） | 3/3 全绿；根 2m00.6s–2m30.4s，夹具 1m32.4s–2m02.6s 重叠 |
| `-OnlyNsh -SerialNsh` | 1 | 4m36.4s（根 2m30.5s + 夹具 1m51.6s） | 全绿；并行平均节省约 2m01s（−43.9%） |
| `-Fast` | 1 | 1m41.6s（Clippy 29.2s + Rust 单测 1m11.9s） | 通过 |
| 默认全量（默认并行，外部并发编译负载） | 1 | 3m39.5s（汇总 3m32.8s；根 `nsh test` 1m53.2s、夹具 `nsh test` 1m29.9s） | 通过 |
| 默认全量（默认并行，提交后安静窗口） | 1 | 2m20.6s（汇总；根 `nsh test` 1m44.8s、夹具 `nsh test` 1m27.3s） | 通过；较修复前热态全量 5m35.8s 节省 3m15.2s（−58.0%，含机器负载差异） |

稳定性证据：修复后夹具 `nsh test` 共 7 轮全量 120/120 通过（单独 1 轮 + 默认并行 3 轮 + 串行 1 轮 +
默认全量 2 轮通过），5 个原抖动测试用例在每轮均通过；`-OnlyNsh` 默认并行 3/3 通过且临时目录/子进程无残留。
残余限制：外部多任务长时间占用全部核心时，既有夹具 `edits plugin settings inline ...`（`App.test.tsx` 插件配置
逐键异步保存偶发丢最后一字，issue-218 记录）曾偶发 1 次；交付最终安静窗口全量通过，本轮未改动插件设置组件。

提交后最终默认全量 `./scripts/check-windows.ps1` 实测：退出码 0，墙钟 141.1s（2m20.6s），静态检查 16.6s、
Clippy 1.1s、Rust 单测 11.1s、脚本离线自测约 2.3s、根 `nsh check` 3.6s / `nsh test` 1m44.8s、
夹具 `nsh check` 3.2s / `nsh test` 1m27.3s（夹具复用根 `target/`）。
