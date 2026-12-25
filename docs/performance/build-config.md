# 开发构建配置：并行度与调试信息

本仓库在根目录提供 `.cargo/config.toml`，对每个工作区/检出生效：

- `[build] jobs = 10`：开发机是 20 线程 CPU，且经常有多个 worker 同时各自冷编译（每个工作区独立
  `target/`）。让每个构建都占满 20 线程会把整机 CPU 打到约 88%，前台交互明显卡顿；固定为 10 给系统、
  编辑器和其它 worker 留出余量。
- `[profile.dev] debug = 1`：Cargo 的 `1`/`limited` 保留行号与模块级调试信息，去掉变量和类型信息。
  完整调试信息让 `target/` 和链接 IO 明显变大，而本项目是 UI 代码，日常构建不需要在调试器里看局部变量。
- `[profile.test]` 默认 `inherits = "dev"`，因此 `cargo test` 与 `cargo clippy --all-targets` 自动使用同一
  份精简调试信息；release 打包不受影响，仍使用根 `Cargo.toml` 的 `lto = "fat"`、`codegen-units = 1`。

临时覆盖（环境变量优先于 `config.toml`，命令行 `-j` 优先于两者）：

```powershell
# 临时放开并行度
$env:CARGO_BUILD_JOBS = 20; cargo build
cargo build -j 20

# 临时恢复完整调试信息，或完全关闭
$env:CARGO_PROFILE_DEV_DEBUG = 2; cargo build
$env:CARGO_PROFILE_DEV_DEBUG = 0; cargo build
```

## 测量方法与结果

测量环境：i5-13600KF（20 逻辑核）、64 GB、Windows 11 10.0.26300、rustc/cargo 1.100.1。测量期间同一台
机器上还有其它 worker 在编译，数字允许噪声。每次都是干净 `target` 上的冷编译：同一工作区、临时
`CARGO_TARGET_DIR`、`CARGO_INCREMENTAL=0`；先临时移出 `.cargo/config.toml` 跑一次（改前：默认 20 并行、
完整调试信息），放回后再跑一次（改后：10 并行、`debug = 1`），每次开始前删除临时 target 目录。

```powershell
$env:CARGO_INCREMENTAL = 0
cargo clippy --locked -p genshin-go-workbench --all-targets -- -D warnings
# 体积：Get-ChildItem $env:CARGO_TARGET_DIR -Recurse -File | Measure-Object Length -Sum
```

### clippy（验收口径）

| 指标 | 改前 | 改后 |
| --- | ---: | ---: |
| 耗时 | 199.1 s | 198.5 s |
| `target/` 体积 | 1 036 042 711 B（988.0 MiB） | 1 036 068 342 B（988.0 MiB） |
| `target/` 文件数 | 4 758 | 4 758 |

`cargo clippy` 和 `cargo check` 一样只生成 metadata、不做 codegen 与链接，因此 `debug` 级别不会改变它的
target 体积；这组数字反映的主要是并行度限制（10 vs 20）的代价——在本来就有其它编译任务争抢的机器上，
墙钟时间没有可测差别。

### 真正 codegen：`cargo build --all-targets`

`debug = 1` 的收益要用真正产出目标文件的命令衡量。同一套冷编译流程再跑两次
`cargo build --locked -p genshin-go-workbench --all-targets`：

| 指标 | 改前 | 改后 |
| --- | ---: | ---: |
| 耗时 | 392.0 s | 377.0 s |
| `target/` 体积 | 5 425 670 472 B（5 174.3 MiB） | 2 968 242 513 B（2 830.7 MiB） |
| `target/` 文件数 | 4 827 | 4 827 |

`target/` 体积下降 45.3%（约 2.29 GiB），文件数相同，说明差的是每个产物里的调试信息，而不是少了产物；
`debug = 1` 同样作用于依赖 crate，所以省下的是整个开发 target。耗时反而少 15.0 s（3.8%），落在共享机器的
噪声范围内，至少可以确认 `jobs = 10` 没有让这次冷编译明显变慢。

跨工作区复用编译产物（sccache）的评估、可选脚本与 CI 结论见 [sccache.md](sccache.md)；
`check-windows.ps1` 的阶段耗时、`-Changed` 增量模式、隔离夹具 target 复用与本地工具链降级见
[check-windows.md](check-windows.md)。
