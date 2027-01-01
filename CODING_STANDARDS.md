# Coding Standards

只保留编译器、Clippy 与 `check-static.ps1` 无法替代的判断性标准；TSX/桥接/测试见 `DESIGN.md`、`ADR-0005`、`testing-seams.md`。

## Rust 模块与接口

- **最小可见性**：默认私有，按需提升为 `pub(super)`/`pub(crate)`/`pub`；不用 `pub use` 重导出内部实现。
- **文档注释**：`pub` 项 `///` 首句为第三人称陈述句并以句号结尾（如 `/// Returns the value.`），独立说明该项。
- **状态与参数内聚**：多处 `match` 同一枚举时提取元数据表/结构；装配函数透传大组参数时封装会话/状态结构。
- **测试隔离**：默认 `cargo test` 不依赖宿主外部目录或个人状态；确需本机真实环境者标 `#[ignore = "原因"]`。
- **替换而非堆叠**：重构/收敛状态时替换旧字段、接口、适配层、旧测试与手写类型，不叠第二套信号/壳/守卫；大文件按职责拆分。

### 工程纪律

以下 5 条吸收自 [ohmyrust 适配评估](docs/validation/skill-fit-ohmyrust.md)（历史评估报告，非规则源），属于 Clippy 无法替代的判断性约束。

- **借用优先**：参数默认 `&str`/`&[T]`/`&T`，仅需持有时才收 `String`/`Vec<T>`/`T`；不必要 `clone()` 先视为接口设计问题。
- **`async` 内不阻塞**：`async fn` 调用链禁用同步文件 I/O、`std::thread::sleep` 或阻塞等待；确需阻塞时下放同步层或 `spawn_blocking`。
- **错误类型分层**：库/可复用模块用 `thiserror` 具体错误，应用入口与跨层编排用 `anyhow` + `context`，不混用两套模型。
- **公开 API 不出现 `Box<dyn Error>`**：公开函数与 trait 方法返回具体错误类型；`Box<dyn Error>` 仅限测试、临时脚本或私有入口。
- **错误分支要有测试**：新增错误分支、状态转移与失败回滚各配针对性用例，不只测成功路径。

### 评审提问（只提问，不加门禁）

- **`UNPINNED_GIT_DEP`**：新增 git 依赖是否 pin `rev`？
- **`TOKIO_FULL_IN_LIB`**：库 crate 是否开 `tokio` 的 `full`？能否只留所需特性？
- **`SILENT_ERROR_DROP`**：`let _ =` 是 Drop 清理还是吞掉可失败路径？错误去哪了？
- **`BLOCKING_IN_ASYNC_FILE`**：`async fn` 触达的 `std::fs`/阻塞等待是否改用异步 API 或 `spawn_blocking`？

`clippy.toml` 不启用 `max-fn-params-bools = 0`（默认阈值 3）；多 bool 扩散先评估 `= 1`；不采纳 `allow-unwrap-in-tests`/`allow-expect-in-tests`。证据：[评估报告](docs/validation/clippy-max-fn-params-bools.md)（历史评估报告，非规则源）。
