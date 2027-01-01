# Coding Standards

只保留编译器、Clippy 与 `check-static.ps1` 无法替代的判断性标准；TSX/桥接/测试见 `DESIGN.md`、`ADR-0005`、`testing-seams.md`。

## Rust 模块与接口

- **最小可见性**：默认私有，按需提升为 `pub(super)`/`pub(crate)`/`pub`；不用 `pub use` 重导出内部实现。
- **文档注释**：`pub` 项 `///` 首句为第三人称陈述句并以句号结尾（如 `/// Returns the value.`），独立说明该项。
- **状态与参数内聚**：多处 `match` 同一枚举时提取元数据表/结构；装配函数透传大组参数时封装会话/状态结构。
- **测试隔离**：默认 `cargo test` 不依赖宿主外部目录或个人状态；确需本机真实环境者标 `#[ignore = "原因"]`。
- **替换而非堆叠**：重构/收敛状态时替换旧字段、接口、适配层、旧测试与手写类型，不叠第二套信号/壳/守卫；大文件按职责拆分。

### 工程纪律

以下吸收自 [ohmyrust 适配评估](docs/validation/skill-fit-ohmyrust.md)（历史评估报告，非规则源）的判断性约束，属于 Clippy 无法替代的设计取舍；可机检的 Rust 硬约束已收口到 `scripts/check-rust-standards.ps1`（带 `-SelfTest` 正反用例），不在本文件重复：

- **借用优先**：参数默认 `&str`/`&[T]`/`&T`，仅需持有时才收 `String`/`Vec<T>`/`T`；不必要 `clone()` 先视为接口设计问题。
- **错误类型分层**：库/可复用模块用 `thiserror` 具体错误，应用入口与跨层编排用 `anyhow` + `context`，不混用两套模型。
- **错误分支要有测试**：新增错误分支、状态转移与失败回滚各配针对性用例，不只测成功路径。

### 评审提问（只提问，不加门禁）

Rust 工程机检项（git 依赖 pin `rev`、库 crate 禁 `tokio` `full`、公开 API 禁 `Box<dyn Error>`、`async fn` 内禁直接阻塞 I/O/sleep/阻塞锁/`block_on`）由 `scripts/check-rust-standards.ps1` 零豁免执行；以下仅保留无法稳定机械化的判断性提问：

- **`SILENT_ERROR_DROP`**：`let _ =` 是 Drop 清理还是吞掉可失败路径？错误去哪了？

`clippy.toml` 不启用 `max-fn-params-bools = 0`（默认阈值 3）；多 bool 扩散先评估 `= 1`；不采纳 `allow-unwrap-in-tests`/`allow-expect-in-tests`。证据：[评估报告](docs/validation/clippy-max-fn-params-bools.md)（历史评估报告，非规则源）。
