# Genshin-Go 性能基线

本文件记录优化前的打包体积与运行时内存基线，以及可复现的测量方法。后续每个优化阶段的前后对比见
[optimizations.md](optimizations.md)。

> 历史说明：本文的测量环境与嵌入资源表记录的是 #137 之前的无类型资料包基线；`assets/encyclopedia.json`、`assets/game-data.json` 等旧资产与 `scripts/compress-assets.ps1` 已在 #146 退役。当前运行时资产为 `assets/encyclopedia-v3.json` 与 `assets/game-data-v2.json`，维护流程见 [../genshin-db.md](../genshin-db.md) 与 [../game-data.md](../game-data.md)。

## 测量环境

| 项目 | 值 |
| --- | --- |
| 基线提交 | `153fd9f`（`main`，`docs: 记录 #55 真实 GOOD 导入与米游社同步验证`） |
| 操作系统 | Windows 11 专业版 10.0.26300（x64） |
| 内存 | 64 GB |
| 工具链 | `rustc 1.100.1`、`cargo 1.100.1`、`nsh 0.6.1 (2f51d86)` |
| 构建配置 | release（`cargo build --locked -p nsh-app-genshin-go --release`、`nsh package --target windows`、`scripts/package-nightly.ps1`），非 debug |
| 数据目录 | 每次运行新建的临时目录（`GENSHIN_GO_DATA_DIR`），首次离线启动路径 |
| 网络 | 关闭外部请求：`GENSHIN_GO_ENCYCLOPEDIA_URL=http://127.0.0.1:9/...`、`GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH=off`、`GENSHIN_GO_IMAGE_CACHE_ORIGIN=`（空） |
| 数据快照 | `GENSHIN_GO_GAME_DATA=assets/game-data.json`、`GENSHIN_GO_PLUGIN_CATALOG=tests/data/plugin-catalog.json` |

管理员权限、游戏启动、真实抓包均不参与测量，所有数字与游戏无关。

## 打包体积基线

| 产物 | 字节 | MiB |
| --- | ---: | ---: |
| `cargo build --release` 的 `nsh-app-genshin-go.exe` | 46 947 840 | 44.77 |
| `nsh package --target windows` 的启动器 `Genshin-Go.exe` | 56 138 752 | 53.54 |
| `nsh package` 的 `Genshin-Go.zip` | 20 347 022 | 19.40 |
| `GenshinGoAgent.dll`（`scripts/build-agent.ps1 -Release`） | 1 015 808 | 0.97 |
| nightly `scripts/package-nightly.ps1` 产出的 zip（启动器 + agent） | 20 778 938 | 19.82 |

nightly zip 只包含三个条目：`Genshin-Go/Genshin-Go.exe`（56 138 752）、
`Genshin-Go/GenshinGoAgent/GenshinGoAgent.dll`（1 015 808）、`Genshin-Go/nsh/app.json`（68）。
打包目录不额外携带 `assets/`：数据包由 `include_str!` / `include_bytes!` 编进启动器。

### 可执行文件分节（`llvm-size --format=sysv`）

| 分节 | 启动器 `Genshin-Go.exe` | 开发 `nsh-app-genshin-go.exe` |
| --- | ---: | ---: |
| `.text` | 32 200 419 | 25 530 947 |
| `.rdata` | 22 299 370 | 20 068 116 |
| `.data` | 81 408 | 80 896 |
| `.pdata` | 1 422 576 | 1 164 288 |
| `.reloc` | 132 644 | 101 544 |

### 嵌入资源

| 资源 | 源文件字节 | 嵌入方式 | 说明 |
| --- | ---: | --- | --- |
| `assets/encyclopedia.json` | 5 515 767 | `include_str!`（`crates/core/src/encyclopedia.rs:29`） | 12 类资料包，单行 JSON，含 `checksum` 字段 |
| `assets/game-data.json` | 623 946 | `include_str!`（`crates/core/src/capture/game_data.rs:21`） | 抓包翻译表 |
| `assets/home-landscape.jpg` | 574 105 | `include_bytes!` 后 base64（`crates/workbench/src/launcher/home.rs:29`） | 首页插图，运行时编码成约 765 KB 的 `data:` URI |
| `assets/growth-material-good-keys.json` | 17 830 | `include_str!`（`crates/workbench/src/inventory/mihoyo.rs:94`） | GOOD 材料键 |

合计约 6.73 MB 资源进入 `.rdata`（首页插图以 base64 形式约占 0.77 MB），占启动器
`.rdata` 的约 30%。`assets/achievement-catalog-zh-cn.json`（355 713 字节）与
`assets/weapon-growth-zh-cn.json`（100 364 字节）只被生成/测试脚本读取，不进二进制。

工具说明：本机未安装 `cargo bloat`（`cargo bloat --version` 报 `no such command`），
因此用本机已有的 `llvm-size`（`C:\Program Files\LLVM\bin\llvm-size.exe`）给出分节尺寸，
并以「改前/改后同一测量口径」比较。`cargo build --timings` 只给编译单元耗时，不能反映
最终体积，故未采用。

## 运行时内存基线

### 方法 A：release 启动器的整进程采样

`scripts/measure-memory.ps1` 启动打包后的 `Genshin-Go.exe`，用 `Start-Process` + `Refresh()`
采样 `WorkingSet64`（工作集）、`PrivateMemorySize64`（私有字节）、`PagedMemorySize64`，
并记录首个顶层窗口出现的时间作为冷启动代理指标。每 250 ms 采样一次，取末段稳定值与峰值。

| 指标 | 数值 |
| --- | ---: |
| 首次出现窗口 | 312 ms |
| 稳定工作集 | 127.0 MB |
| 私有字节（稳定/峰值） | 121.7 / 122.6 MB |

进程在约 540 ms 内进入稳定态；之后 10 秒无增长，说明启动时的解析与首屏加载都已完成。

### 方法 B：`nsh test --target windows --fps` 的页面级采样

`nsh test <perf 测试文件> --filter "perf " --target windows --fps -v` 会每秒输出一行
`fps ... mem <n> MB`。每个页面单独一次打开（独立引擎），取该次运行的最大值。

| 页面 | 峰值 mem（dev host / debug） |
| --- | ---: |
| 首页 | 172.6 MB |
| 游戏资料库 | 168.6 MB |
| 祈愿分析 | 168.8 MB |
| 背包仓库 | 168.9 MB |
| 角色资料 | 168.7 MB |
| 成就管理 | 168.3 MB |

所有页面几乎相同：资料包在启动时就被解析，页面切换不再带来明显增量。该口径是 debug
开发宿主（`nsh test` 的 dev host），绝对值高于 release 启动器，只用于同一口径下的前后比较；
release 绝对值以方法 A 为准。测试文件与截图见 [perf-pages.test.tsx](perf-pages.test.tsx)
（复制到仓库根目录后运行）。

### 方法 C：解析后堆占用（分配器计量）

`crates/core/examples/mem_probe.rs` 用计数分配器测量数据包解析后的堆占用
（`cargo run --release -p genshin-go-core --example mem_probe`）：

| 阶段 | 堆占用 |
| --- | ---: |
| 资料包源文本（静态区，不计入堆） | 5.26 MiB |
| `Data::parse` 后常驻 | 32.11 MiB（解析瞬时峰值 42.69 MiB） |
| 若改用 `serde_json::Value` 常驻 | 36.44 MiB |
| `game-data.json` 的 `Value` 树 | 3.82 MiB |

结论：**5.26 MiB 的内置资料包在启动时被解析成约 32 MiB 的常驻堆**（`Entry.details` 的
`BTreeMap<String, Value>` 是主要部分），约占 release 私有字节 121.7 MB 的 26%；
其余约 90 MB 是 NSH 渲染运行时（wgpu/DX12、字体、纹理、UI 树）与游戏数据表的固定开销。
这是后续优化必须尊重的上限：只改应用层数据结构无法把总量减半。

### 方法 C 后续：`encyclopedia-v3` 强类型资料包

`#142` 把运行时资料包切换到 `GamePack<EntityCatalog>`（8.76 MiB 源文本，raw deflate
1.55 MiB）后，同一探针在源文本释放后测得：

| 阶段 | 堆占用 |
| --- | ---: |
| 资料包源文本（解压后、解析后立即释放） | 8.76 MiB |
| `Data::parse` 后常驻（强类型目录 + 分类引用 + 成就阶段索引） | **11.52 MiB** |
| 对照：旧 v2 `Data::parse` 后常驻 | 32.11 MiB |

强类型目录不再保留逐条 `BTreeMap<String, Value>`，常驻堆下降约 64%，满足 `#142`
的 ≤ 12 MiB 门槛；解析过程中的瞬时峰值不属于常驻占用。

## 复现步骤

```powershell
# 体积
cargo build --locked -p nsh-app-genshin-go --release
nsh package --target windows -o <临时目录>
./scripts/build-agent.ps1 -Release -Destination <目标目录>
./scripts/package-nightly.ps1 -ZipPath <临时目录>\nightly.zip

# 内存（方法 A）
./scripts/measure-memory.ps1 -AppPath <目录>\Genshin-Go\Genshin-Go.exe -Label baseline -Seconds 15

# 页面内存（方法 B）：把 docs/performance/perf-pages.test.tsx 复制到仓库根目录，
# 按 check-windows.ps1 的环境变量布置后执行
nsh test Perf.test.tsx --filter "perf " --target windows --fps -v

# 解析后堆占用（方法 C）
cargo run --release -p genshin-go-core --example mem_probe
```
