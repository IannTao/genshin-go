# Coding Standards

仅保留编译器与 Clippy 无法替代的判断性标准，供 `code-review` 阶段核对。机械门禁见根 `Cargo.toml`（`[workspace.lints]`）、`crates/workbench/src/launcher/tests.rs` 与 `scripts/check-windows.ps1`。

## Rust 模块与接口

- **最小可见性**：默认私有，仅在跨模块必需时提升为 `pub(super)`、`pub(crate)` 或 `pub`（私有模块内冗余 `pub` 已由 `unreachable_pub` 机械拦截，审阅聚焦 `pub(super)` 与 `pub use`）；避免用 `pub use` 重新导出内部实现细节。
- **公开文档注释风格**：`pub` 项的 `///` 首句使用第三人称陈述句并以句号结尾（如 `/// Returns the underlying value.`），独立说明该项是什么或做什么。
- **状态与参数内聚**：避免多处重复 `match` 同一枚举（提取元数据表/结构），避免在 UI 装配函数间透传大组关联参数（封装为会话或状态结构）。
- **测试环境隔离**：默认 `cargo test` 用例不得依赖宿主机器上的外部安装目录或个人状态；确需本机真实环境的用例标 `#[ignore = "原因"]`。

### 工程纪律

以下 5 条吸收自 [ohmyrust 适配评估](docs/agents/skill-fit-ohmyrust.md)，属于 Clippy 无法替代的判断性约束。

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

根 `clippy.toml` 的 `max-fn-params-bools` 暂不启用；启用前需按 Issue [#133](https://github.com/IannTao/genshin-go/issues/133) 评估全量 clippy 受影响的 bool 形参处数与改造量。

## NSH UI 与测试

- **深浅主题单源状态**：直接读取 `nsh_core::prelude::dark()`，通过 `set_color_scheme(...)` 切换，不额外缓存独立的主题 `Signal<bool>`，避免与系统/宿主初始主题脱节。
- **`input` 与 `SignalEquals::Never` 隔离**：将 `input()` 挂载在稳定节点上（切换显隐使用 `computed` + `Styled::hidden`，不放进订阅 `SignalEquals::Never` 信号的 `dynamic`）；对 `SignalEquals::Never` 信号置空前先检查 `get_untracked().is_some()`，避免输入回调重建输入框导致丢字。
- **`test_id` 唯一性**：已挂载视图树由 `LayoutHarness` 断言唯一性（`launcher-page-title` 为各页签共享容器）；审阅仅关注未被 `LayoutHarness` 展开的条件渲染或弹层动态 `test_id`。
