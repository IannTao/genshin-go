# 协议生成说明

`protos.proto` 是唯一的协议源，属于 [ADR-0012](../../../docs/adr/0012-builtin-packet-capture.md) 的 vendored 复用边界：字段号、字段类型与消息形状已按 7.3 协议评审（由上游 `auto-artifactarium` 的 `Update for 7.3` 修订同步 `PacketWithItems` 与 `AvatarDataNotify` 列表字段号），不能从游戏转储或第三方仓库随意重生成。

`src/gen/protos.rs` 由 prost-build 从这份 `.proto` 生成一次后入库，日常构建不运行 codegen，也不要求系统安装 `protoc`。重新生成时使用临时工程（不把 codegen 依赖加回仓库）：

```toml
# Cargo.toml
[dependencies]
prost-build = "=0.14.6"
protox = "=0.10.0"
```

```rust
fn main() {
    let descriptors = protox::compile(["protos.proto"], ["."]).expect("compile proto");
    let mut config = prost_build::Config::new();
    config.out_dir("out");
    config.default_package_filename("protos");
    config.compile_fds(descriptors).expect("generate rust");
}
```

把 `out/protos.rs` 复制到 `src/gen/protos.rs`，保留文件头注释。提交前确认 `.proto` 文本未变，且生成结果只包含生成方式带来的差异。
