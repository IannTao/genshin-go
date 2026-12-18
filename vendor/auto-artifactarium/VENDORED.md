# Vendored auto-artifactarium

- 来源：https://github.com/konkers/auto-artifactarium
- 固定修订：`971b063d65e1ab8a6a411f25422c7a01d4af783c`（`Update for 7.3`，基于此前固定的 `7dafbf0af0bfece23e46382dd3f991d39a5436ac`）
- 许可：MIT，见 `LICENSE`
- 7.3 修订更新了 `PacketWithItems`（列表字段 2 → 14）、`AvatarDataNotify`（列表字段 6 → 3）和 `AvatarDataNotify` / `PlayerStoreNotify` 命令号。
- `src/oodle.rs` 移植自 [tawan475/irminsul](https://github.com/tawan475/irminsul) 的 `crates/auto-artifactarium/src/oodle.rs`（MIT，固定修订 `41e34808fcb7b7345ee8cf9514783b39c7c0c5c9`）：Oodle Network 1 TCP 模式洁净室解码器，用于处理 `PacketHead` 字段 8 声明解压长度的服务器压缩消息（例如 7.3 压缩的 `GetPlayerTokenRsp`）。

## 本地改动

- 依赖中的 `kcp` 改为 `../mhy-kcp` 本地路径，避免构建时解析未固定的 Git 分支。
- 删除上游 `src/main.rs` 示例二进制及仅供它使用的 `clap`、`anyhow` 依赖。
- `GameCommand` 分开保留 protobuf 头与包体，`try_new` 按 `header_len` 与 `data_len` 精确切分，并新增 `parse_header`；登录响应的发送时间改从包头读取。
- 新增 `GameSniffer::verify_login_seed(key_id, seed)`，按响应声明的密钥编号选择内置登录 RSA 私钥校验服务端种子，供上层确认登录响应可信。
- 新增 `keys/gi.json`（来源与固定修订见 `keys/README.md`），并通过 `EMBEDDED_INITIAL_KEYS` 编译期内嵌。
- protobuf 运行时由 rust-protobuf 换成 prost；`protos/protos.proto` 与字段号未改，`GameCommand::parse_proto/parse_header` 改用 `prost::Message::decode`。
- 删除 `build.rs` 与 `protobuf-codegen` 构建依赖。`src/gen/protos.rs` 由 `prost-build 0.14.6`（配合纯 Rust 的 `protox` 生成描述符，不依赖系统 `protoc`）从同一份 `.proto` 生成后入库；日常构建不再运行 codegen，重新生成步骤见 `protos/README.md`。
- `src/wire.rs` 按线格式读取字段，供上游 core 的登录种子发现与结构匹配使用，不再依赖运行时的未知字段存储。
- `GameSniffer` 在命令解密后、登录种子发现前，按方向维护 `oodle::TcpDecoder` 解压 `PacketHead` 字段 8 声明的压缩包体；握手请求时清空，解码失败后该方向跳过后续压缩消息直到下一次握手。
