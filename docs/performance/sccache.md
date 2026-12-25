# sccache 跨工作区编译缓存评估（#167）

结论先行：**默认不接入**。sccache 能缓存大部分依赖编译，但在本机当前的
`jobs = 10` + `debug = 1` 配置下，`-p genshin-go-workbench` 的 clippy/单测本来只需
1.5–5 分钟；缓存空时反而慢 25%–78%，换新 target/新工作区只省 8%–31%（约几十秒到一分半），
与“每个 issue 冷编译 8–15 分钟”的痛点不在同一段（后者包含链接与 NSH 阶段，sccache 不覆盖）。
CI 也不接入（见 [CI 评估](#ci-评估)）。
`scripts/with-sccache.ps1` 只作为可选工具保留，不写进 `.cargo/config.toml`。
按 issue 的三选一口径，本结论是**不接入**：默认构建与 CI 工作流都不改；脚本只是给
“需要反复新建工作区、愿意手动显式启用”的人留的逃生口。

## 测量环境

| 项目 | 值 |
| --- | --- |
| 提交 | `0f5f44f`（`main`） |
| CPU / 内存 | i5-13600KF（20 逻辑核）/ 64 GB |
| 操作系统 | Windows 11 10.0.26300 |
| 工具链 | `rustc 1.100.1`、`cargo 1.100.1` |
| sccache | 0.21.0（GitHub Release 的 `x86_64-pc-windows-msvc` 预编译 zip；`winget` 的 `Mozilla.sccache` 同为 0.21.0） |
| 构建配置 | 仓库根 `.cargo/config.toml`：`jobs = 10`、`debug = 1` |
| 工作区 | A = 本 issue 工作区；B = `git worktree add --detach` 到另一个绝对路径，同一提交、干净 `target` |
| 缓存 | 本地磁盘，独立 `SCCACHE_DIR`，从空目录开始 |

测量期间同一台机器上有 #175 的 worker 在构建测试夹具（`Genshin-Go/175/tests/.fixture`），
出现过多段 CPU 争抢和一次 `Blocking waiting for file lock on package cache`。下文表格标注了
受影响的样本；命中率不受争抢影响，墙钟时间受影响。

## 方法

每次测量都是临时 `CARGO_TARGET_DIR`、`CARGO_INCREMENTAL=0`（增量编译默认不可缓存，
见[失败模式](#失败模式)），同一脚本先 `sccache --zero-stats`，再用 `Stopwatch` 包住：

```powershell
$env:CARGO_TARGET_DIR = '<临时目录>'
$env:CARGO_INCREMENTAL = '0'
$env:RUSTC_WRAPPER = 'C:\path\to\sccache.exe'   # 只在本进程临时设置
$env:SCCACHE_DIR = 'C:\path\to\sccache-cache'
cargo clippy --locked -p genshin-go-workbench --all-targets
cargo test --locked -p genshin-go-workbench --lib
```

基线用同一脚本但不设置 `RUSTC_WRAPPER`。`sccache --show-stats --stats-format json` 记录
命中、未命中、不可缓存请求与缓存体积；机器 CPU 用 `Get-Counter` 采样，sccache 服务内存取
进程工作集峰值。每次 sccache 运行前都换新的 `target` 目录（`-Fresh`），保证“缓存命中后
重新填充 target”与“基线冷编译”可比。

## 结果

### clippy（`-p genshin-go-workbench --all-targets`）

| 场景 | 耗时 | 命中 / 执行 | 命中率 | `target/` |
| --- | ---: | ---: | ---: | ---: |
| 基线，冷 target（A） | 85.8 s | — | — | 992.6 MiB |
| 基线，同 target 再跑（A） | 1.0 s | — | — | 992.6 MiB |
| sccache，空缓存（A） | 153.0 s | 3 / 788 | 0.4% | 992.6 MiB |
| sccache，换新 target（A） | 78.9 s | 690 / 788 | 87.6% | 992.6 MiB |
| sccache，同 target 再跑（A） | 2.2 s | —（Cargo 未调用 rustc） | — | 992.6 MiB |
| 基线，冷 target（B，不同路径）* | 187.0 s | — | — | 992.6 MiB |
| sccache，新工作区 B（共享缓存）* | 161.7 s | 722 / 788 | 91.6% | 992.6 MiB |

\* B 组测量期间机器上有多个 worker 并行编译（#175 夹具、其它 `check-windows.ps1 -Fast`），
两组负载也不完全相同，时间只作量级参考；命中率不受争抢影响。

### test（`-p genshin-go-workbench --lib`）

| 场景 | 耗时 | 命中 / 执行 | 命中率 | `target/` |
| --- | ---: | ---: | ---: | ---: |
| 基线，冷 target（A） | 146.3 s | — | — | 2605.9 MiB |
| sccache，首次 test（缓存中已有 clippy 产物）† | 183.0 s | 336 / 758 | 44.3% | 2605.9 MiB |
| sccache，换新 target（A） | 100.4 s | 752 / 758 | 99.2% | 2605.9 MiB |
| 基线，冷 target（B，不同路径）* | 318.9 s | — | — | 2606.0 MiB |
| sccache，新工作区 B（共享缓存）* | 227.2 s | 657 / 758 | 86.7% | 2605.9 MiB |

† 这一行不是从 0 开始：同一轮评估里 clippy 已先写入部分可复用的 C/C++ 与依赖条目；
它只用于说明首次 test 的冷启动开销，不作为命中率基线。

“换新 target”是把已有的 `target/` 删掉再用同一份缓存重建，等价于新工作区第一次构建；
命中率是 sccache 的 Rust 编译请求口径（不含 rustc 探测调用、链接和测试进程）。

### CPU、内存、磁盘

| 指标 | 不开 sccache | 开 sccache |
| --- | --- | --- |
| clippy 冷缓存墙钟（A） | 85.8 s | 153.0 s（+78%） |
| test 冷缓存墙钟（A） | 146.3 s | 183.0 s（+25%） |
| 全程 CPU 均值 / 峰值（clippy） | 60.2% / 96.2% | 77.2% / 100%（空缓存） |
| 全程 CPU 均值 / 峰值（test） | 49.2% / 99.0% | 63.9% / 99.8%（空缓存） |
| sccache 服务工作集峰值 | — | 64.7 MiB（clippy）、88.6 MiB（test） |
| 磁盘增量 | 每个工作区各一份 `target/`（clippy 0.97 GiB、test 2.5 GiB） | 额外 1053.5 MiB（约 1.03 GiB）共享缓存；`target/` 仍需保留，但删掉可由缓存重建 |

缓存是全局共享的：clippy 与 test 的 Rust 产物分别入缓存（`--emit` 不同），`cc` crate 的
C/C++ 编译也会经 `RUSTC_WRAPPER` 交给 sccache（最后一次 test 运行里统计到 293 次 C/C++ 命中），
所以两者都跑一遍后缓存约 1.03 GiB；sccache 默认上限 10 GiB（`SCCACHE_CACHE_SIZE`），超出按 LRU 淘汰。
缓存读取和解压也吃 CPU/IO，这是空缓存慢、换目录收益被抵消的主要原因。若机器开着火绒
实时扫描，建议把 `SCCACHE_DIR` 加入排除目录。

## 失败模式

- **增量编译不缓存（默认）**：dev/test profile 默认带 `-C incremental`，sccache 0.21 默认把这类
  请求标为不可缓存（`SCCACHE_ALLOW_INCREMENTAL=cache` 可显式放开，但键里剔除了增量目录，
  正确性需自担）。实测连续两次全新 target 的 `cargo test -p genshin-go-proxy-protocol --lib`
  都出现 1 个 `incremental` 不可缓存请求（工作区 crate 每次重编），耗时分别 6.8 s / 7.1 s。
  因此脚本默认设 `CARGO_INCREMENTAL=0`，让工作区 crate 也能进缓存，代价是放弃编辑后的
  增量编译。clippy 只生成 metadata，本次 clippy 测量中没有出现 `incremental` 请求。
- **proc-macro 与 bin 不缓存**：一次 clippy 运行里有 25 个 `crate-type (proc-macro)`、54 个
  `crate-type (bin)` 请求不可缓存（derive 宏、build script、测试二进制），换工作区仍要重编。
  另有 `missing input`、`-o`、`-` 等 rustc 探测调用，属于正常开销。
- **不能跨工作区共用 `CARGO_TARGET_DIR`**：实测把 A 的 target 交给 B 运行，Cargo 直接认为
  全部 fresh（0.5 s 完成、无任何编译），产物是 A 路径的缓存。源码不同就会拿到陈旧结果；
  sccache 只共享“单个编译单元”，不共享 Cargo 的指纹目录。
- **clippy 缓存与 test/build 缓存不通用**：`--emit` 不同会分别写入，缓存体积翻倍；只想要
  “快检”的人可以只给 clippy 开 sccache。
- **默认不开就是安全**：没有 sccache 时 `RUSTC_WRAPPER` 未设置，`cargo build` 行为完全不变；
  脚本会先检查 `sccache` 是否存在，找不到时给出安装提示而不是让构建莫名失败。

## CI 评估

现状（`.github/workflows/windows.yml`）：`pull_request` 触发，用 `Swatinem/rust-cache@v2`
（`shared-key: windows-checks`）缓存 `~/.cargo` 与依赖的 `target/`，工作区 crate 不缓存，
并自动设 `CARGO_INCREMENTAL=0`。抽查最近三次成功的 `Windows checks`：

| run | 整个 job | “Cache Cargo” | “Run Windows checks” | 其中 clippy | 其中 test 编译 |
| --- | ---: | ---: | ---: | ---: | ---: |
| [48926393160](https://github.com/IannTao/genshin-go/actions/runs/48926393160) | 83.5 min | 6 s（`No cache found.`） | 80.6 min | 2m28s | 3m39s + 43s 测试 |
| [48922077273](https://github.com/IannTao/genshin-go/actions/runs/48922077273) | 75.0 min | 6 s | 72.2 min | — | — |
| [48922054203](https://github.com/IannTao/genshin-go/actions/runs/48922054203) | 76.2 min | 7 s | 73.5 min | — | — |

第一次 PR 运行明确打印 `No cache found.`：workflow 只在 `pull_request` 上跑，`main` 从不
保存缓存，而 Actions cache 只允许 PR 读基分支（`main`）的缓存，所以**每个 PR 的第一次
运行都是冷构建**；缓存要到该 PR job 结束时才上传（约 2.5 分钟）。抽查的 job 为 72–81 分钟：
Rust 编译约 7 分钟，其余是 NSH 阶段（应用构建 3m50s）与数段 14–16 分钟的无日志空档
（测试等待，与 sccache 无关）。任务背景里的 13m45s 在本次抽样中没有复现。

sccache + GitHub Actions cache（`SCCACHE_GHA_ENABLED`，或 `mozilla-actions/sccache-action`）
能给 CI 带来的增量有限，且有明确代价：

- 与 `rust-cache` 重复：后者已经缓存依赖 `target/`，命中时依赖根本不重编；sccache 只在
  Cargo.lock/配置变化导致 rust-cache 键失效时补位，而这种场景本仓库并不高频。
- 额度与限流：Actions cache 每仓库 10 GB，与 rust-cache 共用；每次上传/读取都有
  [每分钟 200/1500 次](https://docs.github.com/en/actions/reference/limits)的限制，sccache 按编译
  单元存取，容易触顶。
- 稳定性：GHA 后端本身偏慢（[#1756](https://github.com/mozilla/sccache/issues/1756)、
  [#1485](https://github.com/mozilla/sccache/issues/1485)），0.20.0 起还有 GHA 服务启动超时
  的回归（[#3064](https://github.com/mozilla/sccache/issues/3064)，0.21.0 仍未关闭）。
- 覆盖不到大头：链接（本项目 release `lto="fat"` + `codegen-units=1`）和 NSH 阶段不在
  sccache 范围内。

因此 CI 不接入。若之后要解决 CI 冷构建，优先级更高的是让 `Windows checks` 在 `push: main`
时也运行（或用 `workflow_call` 预热），使 PR 能恢复基分支缓存——那是独立的 CI 改动，
本 issue 不提交。

## 可选用法（本地）

```powershell
# 安装（任选其一）
winget install Mozilla.sccache
# 或下载 https://github.com/mozilla/sccache/releases 的 x86_64-pc-windows-msvc zip 并加入 PATH

./scripts/with-sccache.ps1 clippy -p genshin-go-workbench --all-targets
./scripts/with-sccache.ps1 test -p genshin-go-workbench --lib
# #286 起也可对完整门禁显式启用：未安装时默认路径不受影响，CI 仍不接入
./scripts/check-windows.ps1 -UseSccache
```

脚本只在当前进程设置 `RUSTC_WRAPPER=sccache`、默认 `CARGO_INCREMENTAL=0`，缓存沿用
sccache 自己的默认目录（Windows 通常是 `%LOCALAPPDATA%\Mozilla\sccache`，可用
`SCCACHE_DIR` 覆盖），结束打印累计命中率。
仓库的 `.cargo/config.toml` 不做任何修改；没装 sccache 的人直接 `cargo build` 不受影响。
需要保留增量编译时先 `$env:CARGO_INCREMENTAL = 1` 再运行（此时基本不会命中缓存）。

建议只在“刚建工作区、需要把依赖重编一遍”时使用；日常在同一工作区改代码时，Cargo 自己的
指纹与增量编译更快。清理缓存：`sccache --stop-server` 后删除缓存目录。

## 复现

测量脚本未入库（一次性、依赖本机路径），关键步骤即上面的命令；两个工作区用
`git worktree add --detach <临时路径> <commit>` 创建。sccache 统计用
`sccache --show-stats --stats-format json`，每次运行前 `sccache --zero-stats`。
