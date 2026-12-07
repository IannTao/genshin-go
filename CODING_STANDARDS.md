# Coding Standards

仅保留 Rust 编译器、Clippy（根 `Cargo.toml`）与 `scripts/check-static.ps1` 无法替代的判断性标准。

## Rust 模块与接口

- **最小可见性**：默认私有，仅在跨模块必需时提升为 `pub(super)`、`pub(crate)` 或 `pub`；避免用 `pub use` 重新导出内部实现细节。
- **公开文档注释风格**：`pub` 项的 `///` 首句使用第三人称陈述句并以句号结尾（如 `/// Returns the underlying value.`），独立说明该项是什么或做什么。
- **状态与参数内聚**：避免多处重复 `match` 同一枚举（提取元数据表/结构），避免在 UI 装配函数间透传大组关联参数（封装为会话或状态结构）。
- **测试环境隔离**：默认 `cargo test` 用例不得依赖宿主机器上的外部安装目录或个人状态；确需本机真实环境的用例标 `#[ignore = "原因"]`。

## NSH UI 与测试

- **深浅主题单源状态**：直接读取 `nsh_core::prelude::dark()`，通过 `set_color_scheme(...)` 切换，不额外缓存独立的主题 `Signal<bool>`。
- **`input` 与 `SignalEquals::Never` 隔离**：将 `input()` 挂载在稳定节点上（切换显隐使用 `computed` + `Styled::hidden`，不放进订阅 `SignalEquals::Never` 信号的 `dynamic`）；对 `SignalEquals::Never` 信号置空前先检查 `get_untracked().is_some()`，避免输入回调重建输入框导致丢字。
- **`test_id` 唯一性与视口断言**：新增视图同步覆盖 `LayoutHarness`，使用 `assert_prefix_within_viewport` 校验绝对坐标系边界与 `test_id` 唯一性，并在原地使用顶栏切换验证深浅主题实时响应。
