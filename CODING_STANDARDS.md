# Coding Standards

仅保留 Rust 编译器、Clippy（根 `Cargo.toml`）与 `scripts/check-static.ps1` 无法替代的判断性标准。

## Rust 模块与接口

- **最小可见性**：默认私有，仅在跨模块必需时提升为 `pub(super)`、`pub(crate)` 或 `pub`；避免用 `pub use` 重新导出内部实现细节。
- **公开文档注释风格**：`pub` 项的 `///` 首句使用第三人称陈述句并以句号结尾（如 `/// Returns the underlying value.`），独立说明该项是什么或做什么。
- **状态与参数内聚**：避免多处重复 `match` 同一枚举（提取元数据表/结构），避免在 UI 装配函数间透传大组关联参数（封装为会话或状态结构）。
- **测试环境隔离**：默认 `cargo test` 用例不得依赖宿主机器上的外部安装目录或个人状态；确需本机真实环境的用例标 `#[ignore = "原因"]`。

### 工程纪律

以下 5 条吸收自 [ohmyrust 适配评估](docs/validation/skill-fit-ohmyrust.md)（历史评估报告，非规则源），属于 Clippy 无法替代的判断性约束。

- **借用优先**：参数默认收 `&str` / `&[T]` / `&T`，只有需要持有或转移所有权时才收 `String` / `Vec<T>` / `T`；出现不必要的 `clone()` 先视为接口设计问题。
- **`async` 内不阻塞**：`async fn` 及其调用链中不得使用同步文件 I/O、`std::thread::sleep` 或阻塞等待；确需阻塞时下放到同步层或 `spawn_blocking`。
- **错误类型分层**：库与可复用模块用 `thiserror` 定义具体错误，应用入口与跨层编排用 `anyhow` 并补 `context`，不在同一层混用两套错误模型。
- **公开 API 不出现 `Box<dyn Error>`**：公开函数与 trait 方法返回具体错误类型；`Box<dyn Error>` 只允许出现在测试、临时脚本或私有入口。
- **错误分支要有测试**：新增的错误分支、状态机转移与失败回滚各自配一条针对性用例，不能只覆盖成功路径。

### 静态规则评审提问

以下 4 条只作为评审时的提问，不新增正则门禁：

- **`UNPINNED_GIT_DEP`**：新增的 git 依赖是否 pin 了 `rev`？未 pin 的依赖会随上游分支漂移。
- **`TOKIO_FULL_IN_LIB`**：这个库 crate 是否开了 `tokio` 的 `full`？能否只保留 `io-util` / `net` / `rt` / `sync` / `time` 中实际用到的特性？
- **`SILENT_ERROR_DROP`**：这个 `let _ =` 是 Drop 中的尽力清理，还是吞掉了可失败的数据路径？若是后者，错误去了哪里？
- **`BLOCKING_IN_ASYNC_FILE`**：被 `async fn` 触达的 `std::fs` 或阻塞等待，是否该改用异步 API 或 `spawn_blocking`？

根 `clippy.toml` 不启用 `max-fn-params-bools = 0`：按 [Issue #133 评估](docs/validation/clippy-max-fn-params-bools.md)（历史评估报告，非规则源）实测全量 clippy 命中 95 处 / 54 个文件（其中 71 处生产代码，63 处为单 bool 形参）；继续依赖 `pedantic = "warn"` 下的 Clippy 默认阈值 3。若出现超过 3 个 bool 形参的函数或多 bool 标志位扩散，先评估 `max-fn-params-bools = 1`（13 处多 bool 位置）而不是直接启用 0；无论何时都不采纳 `allow-unwrap-in-tests` / `allow-expect-in-tests`。

## TSX 界面、原生桥接与测试

- **UI 规范与原语复用**：遵循 [DESIGN.md](DESIGN.md) 并复用 [ui/design/tokens.ts](ui/design/tokens.ts)、[ui/design/typography.ts](ui/design/typography.ts)、[ui/design/spacing.ts](ui/design/spacing.ts)、[ui/design/components.tsx](ui/design/components.tsx) 与 [ui/design/icons.ts](ui/design/icons.ts) 的语义令牌、7 档字号、4px 网格与共享组件；禁止硬编码十六进制/`rgb()`/`hsl()` 颜色、白名单外字号、4px 外间距、大于 6px 的容器圆角与 Unicode 伪图标；所有按钮、输入与弹窗组合共享原语，高危确认复用 `ConfirmDialog`，内容弹窗复用 `ContentDialog`，禁止业务 TSX 直接挂载 `AlertDialog` / `Dialog`。
- **零注释性 UI 文案**：遵循 [DESIGN.md](DESIGN.md) §06.4，界面与桥接用户文案只写不可推断的状态、动作与后果；禁止复述标题的副标题、替明显控件写说明书、实现细节泄露（UID 隔离/缓存/懒加载/离线占位/默认折叠/开发环境等）与说教型空态；保留高危 `ConfirmDialog.description`、可操作错误/禁用/只读原因与真实元信息，空态仅简洁原因 + 唯一主 CTA。共享组件不得新增诱导说明文字的 `description`/`subtitle`/`hint` 槽位（`ContentDialog`/`SwitchRow` 无 `description`，`FormRow` 只有 `error`，`EmptyState.message` 可选），并由 `./scripts/check-static.ps1` 零豁免门禁与 `-SelfTest` 正反用例校验。
- **TSX 与 Rust 分层**：所有 TSX/TS 源码统一放在 `ui/` 与测试入口 `tests/.fixture/`，禁止恢复根 `src/`；业务、存储、抓包与平台服务留在 `crates/core`、`crates/workbench` 的纯 Rust 模块，由 `#[native_module("genshin-go/native")]` 暴露强类型 `JsObject` 读取模型；`crates/core` 不依赖任何 `nsh-*` crate，`crates/workbench` 不承载 Rust 页面视图，`apps/desktop` 只保留原生模块注册与窗口启动选项。
- **运行时握手与订阅生命周期**：TSX 根通过 `BridgeHost` / `FixtureHost` / `ProfileHost` 的 `Ready` 事件，在原生运行时与桥接安装完成后再挂载 `AppShell`；原生订阅使用 token 释放（`unsubscribe`），Promise 初始快照与回调竞争时以 `delivered` 守卫避免旧快照覆盖新状态；夹具离线模拟只通过 `genshin-go-workbench` 的 `feature = "fixture"` 注入，不得在生产默认运行时暗中启用。
- **替换而非堆叠（状态与重构）**：页面状态收敛为单一状态机/reducer 时，用替换旧状态字段与失效清单的方式写新结构，不叠第二套信号或复制请求守卫；新增筛选/查询字段必须扩展现有 `QueryState`（见 [docs/architecture/inventory-workspace.md](docs/architecture/inventory-workspace.md)），禁止恢复多份 UID `linkedSignal`、手写选中失效清单或浅转发 props 壳；大文件改动前先按职责拆分。
- **主题与持久化单源**：TSX 只消费 `p()` 的浅/深色语义令牌；Rust 桥接层不缓存独立 UI 外观状态，由 `crates/core` 设置与 `crates/workbench` 服务单源持久化；禁止在 `ui/design/tokens.ts` 之外新增字面色值。
- **测试隔离与视口断言**：TSX 交互测试通过 `App.test.tsx`、`.windows/*.test.tsx` 与 `tests/.fixture/` 覆盖 `1920×1280` 宽屏、`1040×720` 中间宽窗、`760×600` 最小窗口、双主题、键盘默认取消与焦点归还；所有 `nsh test` / `cargo test` 必须使用隔离的临时 `GENSHIN_GO_DATA_DIR` 与 `APPDATA`，测试源码禁止指向真实用户数据目录或调用 `WorkbenchRuntime::native()`；新增 UI 改动按 `AGENTS.md` 运行 `./scripts/capture-ui.ps1 -Seeded` 做真实截图核验。
