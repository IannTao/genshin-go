# 根 `clippy.toml` `max-fn-params-bools` 评估（Issue #133）

> **状态**：一次性评估报告（历史证据），Issue #350 自 `docs/agents/` 迁入 `docs/validation/`；仅作历史证据与追溯，不作为 agent 规则源；现行结论见 [CODING_STANDARDS.md](../../CODING_STANDARDS.md)。
>
> **评估日期**：2026-12-25  
> **基线**：`origin/main` `16a45bf`（含 #273 与 #272）  
> **工具链**：`rustc 1.100.1 (20ddd0171 2026-11-25)`、`clippy 0.1.100`  
> **关联**：[Issue #133](https://github.com/IannTao/genshin-go/issues/133)、[ohmyrust 适配评估](skill-fit-ohmyrust.md) 第六节「优先 3」  
> **结论**：**不启用 `max-fn-params-bools = 0`**；不新增根 `clippy.toml`，保持现有 `[workspace.lints]` 与 Clippy 默认阈值 3；不引入 `allow-unwrap-in-tests` / `allow-expect-in-tests`。

---

## 一、结论摘要

1. **实测受影响面**：新增仅含 `max-fn-params-bools = 0` 的根 `clippy.toml` 后，全量 `cargo clippy --locked --workspace --all-targets` 产生 **95 个 `clippy::fn_params_excessive_bools` 告警，分布在 54 个文件**；其中生产代码 **71 处**，测试专用 **17 处**，测试支持 feature **1 处**，示例夹具 **6 处**。该数字高于背景中 ohmyrust `RAW_BOOL_PARAM` 的约 33 处：`max-fn-params-bools = 0` 会把任意 `>= 1` 个 `bool` 形参都判为告警，本报告以全量 clippy 实测为准。
2. **生产代码结构**：71 处生产位置中，**63 处只有 1 个 `bool` 形参**，8 处有 2–3 个 `bool` 形参；逐处评估后，34 处适合改为两态枚举，13 处适合收拢为参数结构体/上下文对象（含 1 处高风险哈希身份函数），24 处属于语义天然为布尔的 setter、开关、谓词或桥接动作，改成枚举收益很低、反而扩大桥接与调用点改动。
3. **为什么暂不启用**：现有 `[workspace.lints]` 已开启 `pedantic = "warn"`，而 `fn_params_excessive_bools` 的 Clippy 默认阈值是 3；本仓库当前没有函数超过 3 个 `bool` 形参，因此不存在 4+ bool 的实际漏网。把阈值降到 0 会让 95 处同时变成 `-D warnings` 阻断错误，要么改造 47 处生产代码、24 处非生产代码，要么给 24 处自然布尔接口和大量测试/夹具加豁免，收益与成本不成比例。
4. **明确结论**：**不启用 `max-fn-params-bools = 0`**。本票不改动任何源码、不提交实验 `clippy.toml`；清理实验文件后，把评估与结论沉淀为本文并同步到 `CODING_STANDARDS.md`。
5. **再评估触发条件**：出现首个超过 3 个 `bool` 形参的函数（触发 Clippy 默认阈值），或多 bool 标志位持续扩散、团队决定收紧接口风格时，优先评估 **`max-fn-params-bools = 1`**（仅 13 处：8 处生产 + 5 处测试），而不是直接降到 0。届时按第四节可选后续票分阶段收敛；任何情况下都不复制 `allow-unwrap-in-tests` / `allow-expect-in-tests`。

---

## 二、实测步骤与原始数据

### 2.1 实验配置

在独立分支基于 `16a45bf` 只在仓库根新增以下 `clippy.toml`（**没有**任何其它键）：

```toml
max-fn-params-bools = 0
```

未添加 `allow-unwrap-in-tests` 或 `allow-expect-in-tests`；未修改任何 crate 源码或 `Cargo.toml`。

### 2.2 可复核命令与输出

按 `scripts/check-windows.ps1` 相同口径运行 `-D warnings`：

```powershell
cargo clippy --locked --workspace --all-targets -- -D warnings
```

结果：**退出码 101**。`-D warnings` 把 lint 提升为 error，首个受检的 `genshin-data-gen` 在 2 处报错后即终止（`crates/genshin-data-gen/src/pack.rs:169`、`crates/genshin-data-gen/src/repository.rs:435`），依赖它的 crate 与后续目标无法全部展开，因此无法直接枚举 95 处全量。

为了枚举全量位置，使用同一 `--locked --workspace --all-targets` 口径、去掉 `-D warnings` 再运行一次（仅把该 lint 从 error 降回 warning，不影响其它 lint；基线在 `-D warnings` 下本来零告警）：

```powershell
cargo clippy --locked --workspace --all-targets
```

结果：**退出码 0**，输出 **95 条** `warning: more than 0 bools in function parameters`（全部是 `clippy::fn_params_excessive_bools`），没有任何其它 `warning` 或 `error`。其中 Cargo 汇总里的 lib 与 lib test 会把同一位置重复计数（例如 `genshin-go-core` 的 `(lib)` 19 条与 `(lib test)` 26 条含 19 条重复），按 `file:line` 去重后仍为 **95 处 / 54 个文件**。

可复核统计命令（PowerShell）：

```powershell
Set-Content -Path clippy.toml -Value 'max-fn-params-bools = 0' -Encoding utf8NoBOM
$out = cargo clippy --locked --workspace --all-targets 2>&1
($out | Select-String 'more than 0 bools in function parameters').Count   # 95
$locs = $out | Select-String '^\s*--> ' | ForEach-Object {
  ($_.Line -replace '^\s*-->\s*', '').Trim() -replace ':\d+$', ''
} | Sort-Object -Unique
$locs.Count                                                               # 95
$locs | ForEach-Object { ($_ -split ':')[0] } | Group-Object | Sort-Object Name
Remove-Item clippy.toml
```

### 2.3 按范围分布

| 范围 | 文件数 | 合计 | 生产 | 测试 | 测试支持 | 示例夹具 |
|---|---:|---:|---:|---:|---:|---:|
| `crates/agent` | 2 | 2 | 2 | 0 | 0 | 0 |
| `crates/genshin-data-gen` | 2 | 2 | 2 | 0 | 0 | 0 |
| `crates/core` | 16 | 26 | 18 | 7 | 1 | 0 |
| `crates/workbench/src` | 32 | 59 | 49 | 10 | 0 | 0 |
| `crates/workbench/examples` | 2 | 6 | 0 | 0 | 0 | 6 |
| **合计** | **54** | **95** | **71** | **17** | **1** | **6** |

分类口径：

- **生产**：正常 lib / bin 编译路径中的函数，以及 `apps/desktop`、`crates/genshin-data` 等未命中 crate（0 处）。
- **测试**：位于 `#[cfg(test)] mod tests`、`#[cfg(test)]` 文件（`*tests.rs` / `oodle_tests.rs`）或 `#[cfg(all(test, target_os = "windows"))]` 模块中的 helper（17 处）。
- **测试支持**：`crates/core/src/capture/pcap.rs:338` 的 `test_pcapng_with_interfaces`，位于 `#[cfg(any(test, feature = "test-support"))]`；`test-support` 由 `crates/workbench` 的 `[dev-dependencies]` 启用（1 处）。
- **示例夹具**：`crates/workbench/examples/generate_capture_fixture.rs` 与 `generate_login_fixture.rs` 中的夹具生成函数（6 处）。

### 2.4 受影响文件分布

| 文件 | 合计 | 生产 | 测试 | 测试支持 | 示例夹具 |
|---|---:|---:|---:|---:|---:|
| `crates/agent/src/live/schema.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/agent/src/server.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/core/src/achievements/archive.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/core/src/achievements/store.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/core/src/capture/oodle_tests.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/core/src/capture/pcap.rs` | 1 | 0 | 0 | 1 | 0 |
| `crates/core/src/capture/pipeline/export.rs` | 3 | 3 | 0 | 0 | 0 |
| `crates/core/src/capture/pipeline/matcher.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/core/src/game_proxy.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/core/src/game_proxy/test_server.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/core/src/local_db.rs` | 4 | 4 | 0 | 0 | 0 |
| `crates/core/src/local_db/cipher.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/core/src/local_db/migrations.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/core/src/miyoushe/community_sign_in.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/core/src/miyoushe/game_sign_in.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/core/src/plugins/config.rs` | 4 | 2 | 2 | 0 | 0 |
| `crates/core/src/plugins/state.rs` | 3 | 3 | 0 | 0 | 0 |
| `crates/core/src/plugins/store.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/genshin-data-gen/src/pack.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/genshin-data-gen/src/repository.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/examples/generate_capture_fixture.rs` | 4 | 0 | 0 | 0 | 4 |
| `crates/workbench/examples/generate_login_fixture.rs` | 2 | 0 | 0 | 0 | 2 |
| `crates/workbench/src/accounts/bridge.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/accounts/overview.rs` | 4 | 4 | 0 | 0 | 0 |
| `crates/workbench/src/achievements/bridge.rs` | 4 | 4 | 0 | 0 | 0 |
| `crates/workbench/src/app_update.rs` | 5 | 4 | 1 | 0 | 0 |
| `crates/workbench/src/app_update/install.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/app_update/tests.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/workbench/src/capture/sync.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/capture/sync/tests.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/workbench/src/community_sign_in.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/encyclopedia/bridge.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/game_install.rs` | 2 | 1 | 1 | 0 | 0 |
| `crates/workbench/src/game_install/preload_windows.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/workbench/src/game_install/update_windows.rs` | 2 | 1 | 1 | 0 | 0 |
| `crates/workbench/src/game_install/update.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/workbench/src/game_install/verify_windows.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/workbench/src/game_sign_in.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/growth.rs` | 2 | 2 | 0 | 0 | 0 |
| `crates/workbench/src/instance.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/workbench/src/item_icon.rs` | 2 | 2 | 0 | 0 | 0 |
| `crates/workbench/src/launcher.rs` | 3 | 3 | 0 | 0 | 0 |
| `crates/workbench/src/launcher/settings/app_update.rs` | 4 | 4 | 0 | 0 | 0 |
| `crates/workbench/src/launcher/settings/bridge.rs` | 3 | 3 | 0 | 0 | 0 |
| `crates/workbench/src/launcher/settings/library.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/launcher/settings/preferences.rs` | 4 | 4 | 0 | 0 | 0 |
| `crates/workbench/src/launcher/settings/startup.rs` | 2 | 2 | 0 | 0 | 0 |
| `crates/workbench/src/logging.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/native_environment.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/playtime.rs` | 1 | 0 | 1 | 0 | 0 |
| `crates/workbench/src/plugins.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/plugins/bridge.rs` | 1 | 1 | 0 | 0 | 0 |
| `crates/workbench/src/presets/auto_wear.rs` | 2 | 2 | 0 | 0 | 0 |
| `crates/workbench/src/profile_bridge.rs` | 2 | 2 | 0 | 0 | 0 |

### 2.5 生产代码的形参数量分布

- **单 `bool` 形参**：63 / 71 处（88.7%）。
- **2 个 `bool` 形参**：6 处生产 + 5 处测试。
- **3 个 `bool` 形参**：2 处生产（`native_environment.rs:533` 的 `login_item_allowed`、`profile_bridge.rs:850` 的 `automation_status_text`）。
- **超过 3 个 `bool` 形参**：0 处（这正是 Clippy 默认阈值 3 下当前无告警的原因）。

8 处多 bool 生产函数：

| 位置 | 函数 | bool 形参 |
|---|---|---:|
| `crates/core/src/game_proxy.rs:137` | `effective_status` | 2 |
| `crates/workbench/src/accounts/bridge.rs:606` | `header_snapshot` | 2 |
| `crates/workbench/src/accounts/overview.rs:313` | `apply_refresh_outcome` | 2 |
| `crates/workbench/src/launcher.rs:102` | `from_flags` | 2 |
| `crates/workbench/src/native_environment.rs:533` | `login_item_allowed` | 3 |
| `crates/workbench/src/presets/auto_wear.rs:215` | `observe` | 2 |
| `crates/workbench/src/profile_bridge.rs:850` | `automation_status_text` | 3 |
| `crates/workbench/src/profile_bridge.rs:1112` | `preset_card_json` | 2 |

---

## 三、改造方式评估

### 3.1 改造类别统计

| 改造类别 | 生产 | 测试 | 测试支持 | 示例夹具 | 合计 | 工作量估算 |
|---|---:|---:|---:|---:|---:|---|
| 两态枚举 | 34（S 21 / M 13） | 0 | 0 | 0 | 34 | 局部替换，中小 |
| 参数结构体/上下文对象 | 13（S 1 / M 11 / L 1） | 0 | 0 | 0 | 13 | 中到高，1 处高风险 |
| 保留 `bool`（setter/开关/谓词/桥接） | 24（S 23 / M 1） | 0 | 0 | 0 | 24 | 若启用需逐处带 reason 的 `#[expect]` |
| 测试专用 helper | 0 | 17 | 0 | 0 | 17 | 改签名或测试模块豁免 |
| 测试支持 feature helper | 0 | 0 | 1 | 0 | 1 | 可复用已有枚举或豁免 |
| 示例/夹具生成器 | 0 | 0 | 0 | 6 | 6 | 低风险，内部分类 |
| **合计** | **71** | **17** | **1** | **6** | **95** | |

估算口径：**S** 单文件局部改动（约 ≤5 个调用点，0.25–0.5 小时）；**M** 跨 2–3 文件或涉及桥接/多调用点（约 1–3 小时）；**L** 跨 crate/高敏感语义或 20+ 调用点（≥0.5–1 人日）。按此粗估，若强制启用 `max-fn-params-bools = 0` 且全部改造：生产 45 处 S + 25 处 M + 1 处 L 约 **8–10 人日**，再加测试/夹具与回归约 **1–2 人日**，总计约 **9–12 人日**；若保留 24 处自然 bool 并加 `#[expect]`，也仅节省约 1.5 人日，且会引入 24 条豁免噪音。该估算未包含 `nsh test`、夹具与跨层回归的等待时间。

### 3.2 代表性样例（修改前 → 修改后）

#### A. 两态枚举（适合）

把「二选一操作/格式」的 `bool` 换成显式两态枚举，调用点单测可机械覆盖，适合内部 helper 与局部模式参数。

样例 1：DPAPI 加解密（`crates/core/src/local_db/cipher.rs:47`，S）

```rust
// 修改前
fn dpapi_crypt(bytes: &mut [u8], protect: bool) -> Result<Vec<u8>, String>

// 修改后
enum CryptOperation { Protect, Unprotect }
fn dpapi_crypt(bytes: &mut [u8], operation: CryptOperation) -> Result<Vec<u8>, String>
```

样例 2：数值舍入/格式（`crates/core/src/capture/pipeline/export.rs:371`，M；同类还有 `encyclopedia/bridge.rs:1889`）

```rust
// 修改前
pub fn round_stat(percentage: bool, value: f64) -> f64

// 修改后
pub enum StatKind { Percent, Flat }
pub fn round_stat(kind: StatKind, value: f64) -> f64
```

样例 3：非法组合显式化（`crates/workbench/src/launcher.rs:102`，S）

```rust
// 修改前：signed=true 且 failed=true 的组合没有语义，但签名允许
fn from_flags(signed: bool, failed: bool) -> Self

// 修改后
enum SignInFlag { Pending, Signed, Failed } // 或直接构造 SignInOutcome 枚举
fn from_flag(flag: SignInFlag) -> Self
```

#### B. 参数结构体/上下文对象（适合多 bool 或长参数列表）

样例 4：3 个独立布尔权限/环境标志（`crates/workbench/src/native_environment.rs:533`，M，6 个调用点）

```rust
// 修改前
fn login_item_allowed(is_isolated: bool, development_host: bool, packaged: bool) -> bool

// 修改后
struct LoginItemContext {
    isolated: bool,
    development_host: bool,
    packaged: bool,
}
fn login_item_allowed(ctx: LoginItemContext) -> bool
```

样例 5：多 bool 与长上下文（`crates/workbench/src/presets/auto_wear.rs:215`，23 个调用点）

```rust
// 修改前
pub(crate) fn observe(
    &mut self,
    writable: bool,
    global_enabled: bool,
    snapshot_uid: Option<String>,
    snapshot_scene: Option<u32>,
    snapshot_team: Vec<u64>,
    events: &[AgentEvent],
) -> Option<TriggerSignature>

// 修改后
struct WearPermissions { writable: bool, global_enabled: bool }
struct TriggerSnapshot { uid: Option<String>, scene: Option<u32>, team: Vec<u64> }
pub(crate) fn observe(
    &mut self,
    permissions: WearPermissions,
    snapshot: TriggerSnapshot,
    events: &[AgentEvent],
) -> Option<TriggerSignature>
```

样例 6：高敏感哈希身份（`crates/agent/src/live/schema.rs:269`，L）

```rust
// 修改前：已有 #[expect(clippy::too_many_arguments)]，10 个参数
pub(crate) fn artifact_fingerprint(
    guid: u64, config_id: u32, set_id: u32, slot: ArtifactSlot,
    level: u32, rarity: u32, main_stat: &str, sub_stats: &[String],
    locked: bool,
) -> String

// 修改后：结构体收拢输入；必须保证哈希 payload 字节序逐字节不变
struct ArtifactFingerprintInput<'a> { /* 同上字段，locked 可为枚举或 bool 字段 */ }
pub(crate) fn artifact_fingerprint(input: &ArtifactFingerprintInput<'_>) -> String
```

#### C. 保留 `bool`，加带 reason 的 `#[expect]`（若未来启用）

对 TSX 桥接动作、trait 契约、纯状态 setter 或低价值谓词，`bool` 本身就是唯一语义，换成枚举只会增加 ABI/调用点噪音。若未来启用该 lint，应逐处保留签名并标注原因，例如：

```rust
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "桥接动作参数直接对应 TSX 开关状态，布尔是唯一语义"
)]
pub(crate) fn set_sidebar_collapsed(collapsed: bool, _cx: &mut ModuleCx) -> SettingsSnapshot
```

24 处保留候选集中在：`set_sidebar_collapsed` / `set_launch_as_admin` / `set_injection_enabled`（core 与 bridge 各一组）、`set_login_item`（trait）、`set_completion`、`set_plugin_enabled`、`set_game_sign_in_enabled`、`with_completion`、`bool_text`、`sign_in_badge`、`plan_toggle`、`resolve_auto_refresh`、`game_install::message` 等；完整清单见附录。

#### D. 测试、测试支持与夹具（启用时会一并被拦截）

Clipy 的 `max-fn-params-bools` 没有类似 `allow-unwrap-in-tests` 的测试豁免键；一旦启用，测试模块、`examples/` 夹具同样被 `-D warnings` 拦截：

- 17 处测试 helper：例如 `community_sign_in.rs` 的 `request(allow_submission: bool, current: bool)`、`preload_windows.rs` / `verify_windows.rs` / `update_windows.rs` 的 `download_with_access` / `run_repair_with` / `run_with_access`、`instance.rs` 的 `debug_guard_blocks(debug: bool, isolated: bool)`；需要改 helper 签名或在测试模块层面加带 reason 的 `#[expect]`。
- 1 处测试支持 helper：`pcap.rs:338` 的 `big_endian: bool` 可直接复用同文件现有的 `ByteOrder` 枚举。
- 6 处示例夹具：`udp_frame` / `control_frame` 的 `incoming: bool`、`weapon` / `artifact` 的 `lock: bool` 可改为夹具内部枚举或保留 reason。

### 3.3 回归风险估算

| 风险 | 位置/类别 | 说明 |
|---|---|---|
| **高** | `artifact_fingerprint`（L） | 产物指纹被持久化/比较，参数重排或字段类型化时若改变哈希 payload，会造成已有装备身份失配；已有 `too_many_arguments` expect，单独改造需加兼容性测试。 |
| **高** | `app_update` 隔离/更新链路（`with_config`、`helper_inner_with_isolation`、`update_task`） | 涉及独立 helper 进程与真实安装目录清理边界（`isolated_data_dir` 控制是否清理真实 app 目录）；误改可能导致更新清理越界或夹具污染。 |
| **中高** | `presets/auto_wear.rs`、`profile_bridge.rs`、`accounts/overview.rs`、`achievements/bridge.rs` | 多 bool 上下文跨 UI 投影与自动化状态机；`observe` 23 个调用点、`row_display/row_json/group_json` 共享展示配置，跨层回归需要 fixture/UI 测试。 |
| **中** | `launcher/settings/bridge.rs` 与 `plugins/bridge.rs` 的桥接 setter/动作、`launcher/settings/preferences.rs` | 参数由 TSX 侧生成调用，改枚举可能改动 native module 投影契约，需要同步 `nsh test` 与夹具。 |
| **中** | `local_db.rs::select_uid`（18 调用点）、`migrations`/`cipher`、`app_update` URL 策略 | 本地数据库 UID 创建副作用、连接只读/读写模式、更新清单 loopback 策略属于安全/数据边界，枚举化须保持分支语义逐项等价。 |
| **低** | 纯内部 helper 枚举（S 类）与测试/夹具 helper | 单文件、调用点少，靠现有 unit tests + clippy + `nsh test` 即可回归。 |

---

## 四、若未来改判启用：分阶段方案（本轮不实施、不开票）

仅在触发条件满足且决定收紧时，按最小风险顺序拆票（本轮不做任何改造）：

| 阶段/票 | 目标 | 涉及范围 | 验收标准 | 估算 | 依赖 |
|---|---|---|---|---|---|
| 可选票 A：多 bool（阈值 1） | 收口 8 处生产多 bool + 5 处测试多 bool，新增根 `clippy.toml` 设 `max-fn-params-bools = 1` | `game_proxy.rs`、`accounts/bridge.rs`、`accounts/overview.rs`、`launcher.rs`、`native_environment.rs`、`presets/auto_wear.rs`、`profile_bridge.rs`、`community_sign_in.rs`、`preload_windows.rs`、`verify_windows.rs`、`update_windows.rs`、`instance.rs` | 13 处均有显式枚举/结构体（测试 helper 可带 reason expect），clippy `-D warnings` 无告警；`check-static.ps1` + `check-windows.ps1` 串行通过 | 2–3 人日 | 无 |
| 可选票 B：core/agent/generator 单 bool 收敛 | 改造 core 18（除保留候选外）、agent 2、genshin-data-gen 2 中的枚举/结构体；测试 7 + test-support 1 同步处理 | `crates/core`、`crates/agent`、`crates/genshin-data-gen` | 范围内 `max-fn-params-bools = 0` 无告警或仅有带 reason 的 `#[expect]`；`cargo test --lib` 与 `check-static.ps1` 通过 | 2–3 人日 | 可选票 A（共享类型先落） |
| 可选票 C：workbench 单 bool 收敛与外设处理 | 收敛 `workbench/src` 49 处生产中的枚举/结构体、10 处测试 helper 与 6 处 examples 夹具 | `crates/workbench`（含 `examples/`） | 同上，且 fixture `nsh check` / `nsh test` 与全量 `check-windows.ps1` 串行通过 | 4–6 人日 | 可选票 B |
| 可选票 D：最终启用阈值 0 | 根 `clippy.toml` 写入 `max-fn-params-bools = 0`（仅此单键），清理临时豁免并全量回归 | 仓库根、`CODING_STANDARDS.md` | 全量 clippy `-D warnings` 退出码 0；`check-static.ps1` 与串行 `check-windows.ps1` 退出码 0；确认无 `allow-unwrap-in-tests` / `allow-expect-in-tests` | 0.5 人日 | 可选票 A/B/C |

---

## 五、`allow-unwrap-in-tests` / `allow-expect-in-tests` 核对

- 本次实验的 `clippy.toml` 只有 `max-fn-params-bools = 0` 一行，**未**写入 `allow-unwrap-in-tests` 或 `allow-expect-in-tests`；评估完成后实验文件不提交、不落库。
- 这两个键会放松 `[workspace.lints.clippy]` 的 `unwrap_used = "deny"` 与 `expect_used = "warn"`（二者覆盖测试目标），与仓库现有纪律相反，结论是**不采纳**。未来若因其它原因新建根 `clippy.toml`，也不得顺带复制这两个键。

---

## 六、附录：95 处位置与建议改造方式

说明：`S/M/L` 为工作量估算；「保留 bool」表示若未来启用，需要带 `reason` 的 `#[expect(clippy::fn_params_excessive_bools)]` 或维持现状。

| # | 文件:行 | 分类 | 估算 | 说明 |
|---:|---|---|---|---|
| 1 | `crates/agent/src/live/schema.rs:269` | 结构体/上下文 | L | 10 参数哈希身份：ArtifactFingerprintInput + 枚举/结构体字段，需防指纹格式变化 |
| 2 | `crates/agent/src/server.rs:287` | 两态枚举 | S | PipeInstance::First/Subsequent |
| 3 | `crates/genshin-data-gen/src/pack.rs:169` | 两态枚举 | S | VerifyPolicy::ReleaseMinimums/Default |
| 4 | `crates/genshin-data-gen/src/repository.rs:435` | 两态枚举 | S | OutputPolicy::Replace/RequireEmpty |
| 5 | `crates/core/src/achievements/archive.rs:171` | 保留 bool | S | builder setter，bool 语义自然 |
| 6 | `crates/core/src/achievements/store.rs:113` | 保留 bool | S | 状态 setter |
| 7 | `crates/core/src/capture/pcap.rs:338` | 测试支持 | S | cfg(any(test, feature=test-support)) 测试快照 helper |
| 8 | `crates/core/src/capture/pipeline/export.rs:274` | 保留 bool | S | lock 是数据字段，直接透传 |
| 9 | `crates/core/src/capture/pipeline/export.rs:296` | 保留 bool | S | lock 是数据字段，直接透传 |
| 10 | `crates/core/src/capture/pipeline/export.rs:371` | 两态枚举 | M | StatKind::Percent/Flat，11 个调用点 |
| 11 | `crates/core/src/capture/pipeline/matcher.rs:216` | 两态枚举 | S | TimestampPresence::Present/Absent |
| 12 | `crates/core/src/game_proxy.rs:137` | 结构体/上下文 | M | ProxyGating{injection,agent}（4 种合法组合，非二态） |
| 13 | `crates/core/src/local_db/cipher.rs:47` | 两态枚举 | S | CryptOperation::Protect/Unprotect |
| 14 | `crates/core/src/local_db/migrations.rs:35` | 两态枚举 | S | AccessMode::ReadOnly/ReadWrite |
| 15 | `crates/core/src/local_db.rs:159` | 两态枚举 | S | CipherReady::Now/Deferred |
| 16 | `crates/core/src/local_db.rs:209` | 两态枚举 | M | CreatePolicy::ExistingOnly/CreateIfMissing，18 个调用点 |
| 17 | `crates/core/src/local_db.rs:439` | 保留 bool | S | 状态 setter |
| 18 | `crates/core/src/local_db.rs:670` | 两态枚举 | S | AccessMode，与 migrations 共用 |
| 19 | `crates/core/src/plugins/config.rs:133` | 保留 bool | S | bool 文本转换，bool 是唯一输入 |
| 20 | `crates/core/src/plugins/config.rs:535` | 两态枚举 | S | Utf16Endian::Little/Big |
| 21 | `crates/core/src/plugins/state.rs:35` | 保留 bool | S | 状态 setter |
| 22 | `crates/core/src/plugins/state.rs:114` | 保留 bool | S | 内部 SQL 状态装载字段 |
| 23 | `crates/core/src/plugins/state.rs:128` | 保留 bool | S | 内部 SQL 持久化字段 |
| 24 | `crates/core/src/capture/oodle_tests.rs:119` | 测试 | S | cfg(test) 模块测试 helper |
| 25 | `crates/core/src/game_proxy/test_server.rs:385` | 测试 | S | cfg(all(test, windows)) 测试 helper |
| 26 | `crates/core/src/miyoushe/community_sign_in.rs:304` | 测试 | S | mod tests helper |
| 27 | `crates/core/src/miyoushe/game_sign_in.rs:326` | 测试 | S | mod tests helper |
| 28 | `crates/core/src/plugins/config.rs:651` | 测试 | S | mod tests helper |
| 29 | `crates/core/src/plugins/config.rs:663` | 测试 | S | mod tests helper |
| 30 | `crates/core/src/plugins/store.rs:399` | 测试 | S | mod tests helper |
| 31 | `crates/workbench/src/accounts/bridge.rs:606` | 结构体/上下文 | M | HeaderState{needs_renewal, refreshing} |
| 32 | `crates/workbench/src/accounts/overview.rs:219` | 两态枚举 | M | RefreshOrigin::Manual/Auto，跨 3 函数透传 |
| 33 | `crates/workbench/src/accounts/overview.rs:264` | 两态枚举 | M | RefreshOrigin::Manual/Auto |
| 34 | `crates/workbench/src/accounts/overview.rs:313` | 结构体/上下文 | M | RefreshOutcomeCtx{origin, role_synced} |
| 35 | `crates/workbench/src/accounts/overview.rs:450` | 保留 bool | S | 展示态谓词 |
| 36 | `crates/workbench/src/achievements/bridge.rs:379` | 两态枚举 | S | TargetCompletion::Done/Pending |
| 37 | `crates/workbench/src/achievements/bridge.rs:510` | 结构体/上下文 | M | AchievementViewOptions{show_version} 复用于 3 函数 |
| 38 | `crates/workbench/src/achievements/bridge.rs:565` | 结构体/上下文 | M | AchievementViewOptions{show_version} |
| 39 | `crates/workbench/src/achievements/bridge.rs:667` | 结构体/上下文 | M | AchievementViewOptions{show_version} |
| 40 | `crates/workbench/src/app_update/install.rs:849` | 两态枚举 | M | IsolationMode::Isolated/Shared |
| 41 | `crates/workbench/src/app_update.rs:476` | 两态枚举 | M | IsolationMode::Isolated/Shared |
| 42 | `crates/workbench/src/app_update.rs:1626` | 两态枚举 | M | UrlPolicy::AllowLoopback/Production，与 is_allowed_asset_url 共用 |
| 43 | `crates/workbench/src/app_update.rs:1674` | 两态枚举 | M | UrlPolicy::AllowLoopback/Production |
| 44 | `crates/workbench/src/app_update.rs:1742` | 两态枚举 | S | PartOpenMode::Append/Truncate |
| 45 | `crates/workbench/src/capture/sync.rs:459` | 结构体/上下文 | M | StopNoticeInput{stop,summary,diagnosis,counts,complete,flush_error} 收拢 6 参数 |
| 46 | `crates/workbench/src/community_sign_in.rs:365` | 两态枚举 | S | SubmissionMode::Allow/Blocked |
| 47 | `crates/workbench/src/encyclopedia/bridge.rs:1889` | 两态枚举 | M | StatFormat::Percent/Flat，5 个调用点 |
| 48 | `crates/workbench/src/game_install/update_windows.rs:332` | 两态枚举 | M | PreloadConflict::Allow/Break |
| 49 | `crates/workbench/src/game_install.rs:367` | 保留 bool | M | 展示开关，调用点较多，收益低 |
| 50 | `crates/workbench/src/game_sign_in.rs:336` | 两态枚举 | S | RenewalState::Renewed/Expired |
| 51 | `crates/workbench/src/growth.rs:363` | 两态枚举 | S | GameMode::Standard/Wonderland，与 518 共用 |
| 52 | `crates/workbench/src/growth.rs:518` | 两态枚举 | S | GameMode::Standard/Wonderland |
| 53 | `crates/workbench/src/item_icon.rs:46` | 两态枚举 | S | IconVariant::Set/Item，与 258 共用 |
| 54 | `crates/workbench/src/item_icon.rs:258` | 两态枚举 | S | IconVariant::Set/Item |
| 55 | `crates/workbench/src/launcher/settings/app_update.rs:119` | 两态枚举 | S | QuitPolicy::QuitWhenStarted/Stay |
| 56 | `crates/workbench/src/launcher/settings/app_update.rs:157` | 保留 bool | S | 事件结果标志 |
| 57 | `crates/workbench/src/launcher/settings/app_update.rs:281` | 两态枚举 | S | CheckTrigger::User/AfterSwitch |
| 58 | `crates/workbench/src/launcher/settings/app_update.rs:314` | 两态枚举 | S | QuitPolicy::QuitWhenStarted/Stay |
| 59 | `crates/workbench/src/launcher/settings/bridge.rs:620` | 保留 bool | S | 桥接 setter，TSX 布尔开关 |
| 60 | `crates/workbench/src/launcher/settings/bridge.rs:766` | 保留 bool | S | 桥接 setter，TSX 布尔开关 |
| 61 | `crates/workbench/src/launcher/settings/bridge.rs:870` | 保留 bool | S | 桥接动作参数，TSX 按钮参数 |
| 62 | `crates/workbench/src/launcher/settings/library.rs:306` | 保留 bool | S | 配置 bool + 字符串覆盖，谓词 |
| 63 | `crates/workbench/src/launcher/settings/preferences.rs:115` | 两态枚举 | M | LaunchOrigin::Startup/Manual，与 420 共用，9 调用点 |
| 64 | `crates/workbench/src/launcher/settings/preferences.rs:284` | 保留 bool | S | setter |
| 65 | `crates/workbench/src/launcher/settings/preferences.rs:366` | 保留 bool | S | setter |
| 66 | `crates/workbench/src/launcher/settings/preferences.rs:420` | 两态枚举 | M | LaunchOrigin::Startup/Manual |
| 67 | `crates/workbench/src/launcher/settings/startup.rs:40` | 保留 bool | S | trait 方法契约 |
| 68 | `crates/workbench/src/launcher/settings/startup.rs:85` | 保留 bool | S | 能力谓词 |
| 69 | `crates/workbench/src/launcher.rs:102` | 两态枚举 | S | flags 存在 signed+failed 非法组合，改用显式状态枚举/构造 |
| 70 | `crates/workbench/src/launcher.rs:114` | 保留 bool | S | 展示谓词 |
| 71 | `crates/workbench/src/launcher.rs:475` | 保留 bool | S | trait 实现占位 |
| 72 | `crates/workbench/src/logging.rs:121` | 两态枚举 | M | LogSink::File/Stderr，构造入口收拢 |
| 73 | `crates/workbench/src/native_environment.rs:533` | 结构体/上下文 | M | LoginItemContext{isolated,development,packaged}，6 调用点 |
| 74 | `crates/workbench/src/plugins/bridge.rs:426` | 保留 bool | S | 桥接 setter |
| 75 | `crates/workbench/src/plugins.rs:169` | 保留 bool | S | 状态 setter |
| 76 | `crates/workbench/src/presets/auto_wear.rs:215` | 结构体/上下文 | M | WearPermissions + TriggerSnapshot，23 调用点 |
| 77 | `crates/workbench/src/presets/auto_wear.rs:818` | 结构体/上下文 | S | WearPermissions 共用 |
| 78 | `crates/workbench/src/profile_bridge.rs:850` | 结构体/上下文 | M | AutomationStatus{enabled,writable,global_enabled} 或状态枚举 |
| 79 | `crates/workbench/src/profile_bridge.rs:1112` | 结构体/上下文 | M | PresetCardState{writable,configuring_auto} |
| 80 | `crates/workbench/examples/generate_capture_fixture.rs:73` | 示例夹具 | S | 示例夹具生成器 |
| 81 | `crates/workbench/examples/generate_capture_fixture.rs:90` | 示例夹具 | S | 示例夹具生成器 |
| 82 | `crates/workbench/examples/generate_capture_fixture.rs:114` | 示例夹具 | S | 示例夹具生成器 |
| 83 | `crates/workbench/examples/generate_capture_fixture.rs:128` | 示例夹具 | S | 示例夹具生成器 |
| 84 | `crates/workbench/examples/generate_login_fixture.rs:58` | 示例夹具 | S | 示例夹具生成器 |
| 85 | `crates/workbench/examples/generate_login_fixture.rs:75` | 示例夹具 | S | 示例夹具生成器 |
| 86 | `crates/workbench/src/app_update.rs:502` | 测试 | S | #[cfg(test)] helper |
| 87 | `crates/workbench/src/app_update/tests.rs:97` | 测试 | S | cfg(test) 测试文件 helper |
| 88 | `crates/workbench/src/capture/sync/tests.rs:307` | 测试 | S | cfg(test) 测试文件 helper |
| 89 | `crates/workbench/src/game_install/update.rs:620` | 测试 | S | mod tests helper |
| 90 | `crates/workbench/src/game_install/preload_windows.rs:826` | 测试 | S | mod tests helper |
| 91 | `crates/workbench/src/game_install/verify_windows.rs:855` | 测试 | S | mod tests helper |
| 92 | `crates/workbench/src/game_install/update_windows.rs:1117` | 测试 | S | mod tests helper |
| 93 | `crates/workbench/src/game_install.rs:2569` | 测试 | S | mod tests helper |
| 94 | `crates/workbench/src/instance.rs:542` | 测试 | S | mod tests helper |
| 95 | `crates/workbench/src/playtime.rs:728` | 测试 | S | mod tests helper |
