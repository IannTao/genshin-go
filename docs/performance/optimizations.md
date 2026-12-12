# 打包体积与运行时内存优化记录

基线与测量方法见 [baseline.md](baseline.md)。本文件记录每个优化阶段的改动、前后数字、代价，以及没有做到的部分和原因。

> 历史说明：阶段 2 的 `scripts/compress-assets.ps1` 与旧投影脚本已在 #146 退役；现在由 `genshin-data-gen pack` 直接生成 `assets/encyclopedia-v3.json.deflate` 与 `assets/game-data-v2.json.deflate`。

## 结论

| 指标 | 基线 | 现在 | 变化 |
| --- | ---: | ---: | ---: |
| nightly 启动器 `Genshin-Go.exe` | 56 138 752 B | 30 621 696 B | **−45.5%** |
| `cargo build --release` 的 `nsh-app-genshin-go.exe` | 46 947 840 B | 16 979 456 B | **−63.8%** |
| `GenshinGoAgent.dll` | 1 015 808 B | 599 552 B | **−41.0%** |
| nightly zip（启动器 + 代理） | 20 778 938 B | 14 264 820 B | **−31.3%** |
| 启动到空闲的工作集 / 私有字节 | 127.0 / 121.7 MB（多次 121.4–123.7） | 121.1 / 122.4 MB（多次 121.5–128.4） | 约 0（波动 ±2 MB） |
| 启动到空闲的首个窗口时间 | 306 ms | 约 250–310 ms | 约 0 |
| 页面峰值（dev host，`--fps`，见阶段 3） | 163–173 MB | 160–167 MB | −2% ～ −5%（噪声量级） |

**体积**：启动器接近减半（−45.5%），仓库自身的 release 产物已减到三分之一，代理 DLL −41%；nightly zip −31%。
**内存**：没有下降。下面「为什么内存没能减半」给出实测归因：应用能支配的只有约 32 MB 的资料包解析快照，
其余约 90 MB 是 NSH 渲染运行时，不在本仓库内。

## 阶段 1：release 构建配置

改动：

- `Cargo.toml`：`[profile.release]` 设为 `opt-level = "s"`、`lto = "fat"`、`codegen-units = 1`、
  `strip = "symbols"`、`panic = "abort"`。
- `scripts/package-nightly.ps1`：`nsh package` 在 `.nsh/rust`（nsh 自己的 workspace）里构建启动器，
  根 `Cargo.toml` 的 profile 传不进去，因此打包脚本通过 Cargo 的 profile 环境变量
  （`CARGO_PROFILE_RELEASE_*`）把同一组设置交给那次构建，并在结束时恢复环境。

`panic = "abort"` 只用于本仓库：仓库内没有 `catch_unwind`；nsh 运行时在组件错误边界里用
`catch_unwind`，所以启动器（nsh 构建）仍保持 unwind，只有 `panic` 的代价被放弃在仓库自身的产物上。

启动器分阶段体积（同一测量口径，`llvm-size`）：

| 阶段 | 启动器 exe | `.text` | `.rdata` | `.pdata` |
| --- | ---: | ---: | ---: | ---: |
| 基线 | 56 138 752 | 32 200 419 | 22 299 370 | 1 422 576 |
| 阶段 1（LTO / cgu / strip，`opt-level = 3`） | 约 46.9 MB | — | — | — |
| 阶段 2（+ 资源压缩） | 41 852 928 | 31 012 435 | 9 613 812 | 1 100 232 |
| 阶段 3（+ `opt-level = "s"`） | 30 621 696 | 21 209 797 | 8 349 340 | 934 572 |

代价：

- 构建变慢：`cargo build --release` 由 2 分 53 秒变为 5 分 53 秒；`nsh package` 的启动器构建由约 3 分变为
  6–9 分（fat LTO）。nightly 的 60 分钟上限仍有余量。
- `opt-level = "s"` 用少量 CPU 速度换体积。实测首个窗口时间（306 ms → 约 250–310 ms，多次取样）没有退化；
  这是 UI 进程，耗时主要在绘制，尺寸优化没有带来可测量的启动差异。页面内的逐帧耗时没有在 release 产物上
  单独埋点，属于本阶段接受的取舍。
- `strip = "symbols"`：panic 回溯只剩地址，需要 `.pdb`（构建时仍生成，未随包分发）。

## 阶段 2：内置资料包压缩

改动：

- `scripts/compress-assets.ps1` 把 `assets/encyclopedia.json`、`assets/game-data.json` 压成 raw deflate
  （`assets/*.json.deflate`），写入前做完整往返校验。
- `crates/core/src/assets.rs` 用 `flate2`（`rust_backend`，纯 Rust，随 `zip` 已在依赖图内）解压；
  `crates/core/src/encyclopedia.rs` 与 `capture/game_data.rs` 改为 `include_bytes!` 压缩块，首次使用时
  解压并解析，解压出的文本用完即释放。
- 两个 `cargo test` 守护测试（`bundled_blob_decodes_to_the_asset_file`）要求压缩块解压后与 `assets/*.json`
  逐字节相同，资源更新忘记重新压缩时测试会失败。
- `scripts/build-encyclopedia.ps1`、`scripts/build-game-data.ps1` 在写出默认路径后自动调用压缩脚本。

数字：`.rdata` 减少 5.05 MB（5 515 767 + 623 946 → 1 062 046 + 33 019 字节，压缩比 5.19x / 18.90x）。
启动器 46.9 MB → 41.85 MB。

代价：首次需要资料包时多一次解压（1.06 MB → 5.5 MB，实测约 20–30 ms），之后常驻的是解析后的结构，与改动前一致。
仓库多两个共约 1.1 MB 的派生文件；`compress-assets.ps1` 可重建，守护测试保证不漂移。

## 阶段 3：资料包惰性解析（内存，未带来实测收益）

改动：`Encyclopedia::open` 只读包头（缓存外层 + 部分解压取 `gameVersion`），`data()` 第一次被调用时才
解压并解析整包，失败时按原逻辑回退到内置资料包；`data()` 因此返回 `Result`，采集材料键改为按需构造。

实测：**常驻内存没有变化**（121.7–123.7 MB → 122.4 MB）。原因是 `launcher/sidebar.rs::panel` 在启动时
构建**所有**页面（`with_scope` 无条件调用内容闭包，页面只是被 `Styled::hidden` 隐藏），所以资料库页在启动
时就调用 `data()`，解析只是从 `open_library` 挪到了同一帧稍后的页面构建。

页面级采样（`nsh test Perf.test.tsx --filter "perf " --target windows --fps -v`，dev host、debug，
每个页面一次独立打开，取该次最大值）：

| 页面 | 基线 | 现在 |
| --- | ---: | ---: |
| 首页 | 163.0 MB | 159.9 MB |
| 游戏资料库 | 172.6 MB | 167.4 MB |
| 祈愿分析 | 168.6 MB | 164.0 MB |
| 背包仓库 | 168.8 MB | 163.8 MB |
| 角色资料 | 168.9 MB | 164.0 MB |
| 成就管理 | 168.7 MB | 164.1 MB |

降幅 2%～5%，在 debug 宿主的页级噪声范围内，不作为内存收益对外宣称；release 绝对值以整进程采样为准（无变化）。

保留它的理由：解析与 `open` 解耦，资料包不可用时不再阻塞打开；它是「按页面构建」改造的前置接口。
如果评审认为没有收益的复杂度不值得，可以按文末的回滚方式连同阶段 2 一起撤销，不影响阶段 1 的数字。

## 为什么内存没能减半

用计数分配器（`crates/core/examples/mem_probe.rs`）测得：

| 组成 | 常驻 | 来源 |
| --- | ---: | --- |
| 资料包解析后的 `Data` | 32.11 MiB | `Entry.details: BTreeMap<String, Value>` 为主 |
| 抓包数据表解析 | 约 4 MiB | `GameData`（启动后按需，命中时解析） |
| 其余约 86 MB | — | NSH 运行时：Direct2D/DirectWrite、字体、纹理、UI 树 |

release 进程私有字节 122.4 MB 中，本仓库代码能支配的只有约 32 MB。即使把资料包整包丢掉，也只能到约 90 MB，
离 61 MB（减半）还差 30 MB，而这 30 MB 属于渲染框架（`nsh-platform-windows` 0.6.1 预编译运行时，
仓库只能通过 nsh 打包，不能改它的代码）。因此「内存减半」在当前架构下不成立，硬凑只能靠删页面或藏数据，
那属于任务明确禁止的做法。

### 后续还能做什么（未实施，给出估算）

1. **资料包按需解析**：把 `Entry.details` 从 `Value` 树换成原文切片 + `OnceLock` 解析缓存。`Value` 树约
   27 MB 是节点与字符串开销，原文只要约 5 MB，预计 −20 MB（≈ −16%）。代价是详情页每次取字段要解析一次
   小 JSON，需要 48 处调用点改造，并要防止渲染循环里重复解析。
2. **页面按需构建**：`panel` 目前启动时构建全部页面。改成首次进入才构建、之后复用，可省掉未访问页面的
   控件树与派生索引（成就目录、背包映射）。风险是切页时页面内 signal 状态（搜索词、分页）会重建。
3. **nsh 启动器功能裁剪**：打包出的运行时带着 editor、math、plot、rich-editor、term、emoji-picker 等
   本应用不用的特性，是 `.text` 的主要部分（21.2 MB）。需要 nsh 支持按应用裁剪 runtime 特性，仓库侧无法完成。

## 功能验证

- `cargo test --locked --lib`：核心 196 + 工作台 176 全通过（含新增的压缩块守护测试与惰性解析测试）。
- `nsh test`：32 个 TSX 用例全通过（`Perf.test.tsx` 的截图用例需要真实窗口，已从仓库根目录移除，仅作为
  测量夹具保留在本目录）。
- `./scripts/check-windows.ps1`：全量通过——格式、零宽字符、架构分层、工作台 UI 门禁、NSH 版本同步、
  文档链接、clippy `-D warnings`、单元测试、资料包与 issue 脚本离线测试、NSH 根项目 32 个用例、
  隔离夹具 72 个用例。
- 页面截图对比：同一 harness 在优化前后各截 6 张（首页、游戏资料库、祈愿分析、背包仓库、角色资料、成就管理），
  SHA256 **逐张完全相同**，说明 UI 像素级无差异；截图未入库（`__perf_shots__/` 已被 `.gitignore` 之外的临时目录覆盖）。

## 回滚

提交划分（`git log --oneline`）：

- 阶段 1：`build: release 构建按体积优化`（`Cargo.toml` + `scripts/package-nightly.ps1`）。单独 `git revert`
  即回到原来的 release 构建，体积回到 56.1 MB。
- 阶段 2 + 3：`perf: 压缩内置资料包并在首次访问时解析`。两者共用 `crates/core/src/encyclopedia.rs`，
  合成一个提交；`git revert` 会把 `include_bytes!` 回到 `include_str!`、`data()` 回到返回 `Arc<Data>`，
  并删除 `assets/*.deflate` 与 `crates/core/src/assets.rs`。
- 文档与测量工具：`docs: 记录性能基线与优化前后对比`，只增不改，可独立回滚。
