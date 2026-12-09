# Vendored auto-artifactarium

- 来源：https://github.com/konkers/auto-artifactarium
- 固定修订：`7dafbf0af0bfece23e46382dd3f991d39a5436ac`（`Update for 7.2`）
- 许可：MIT，见 `LICENSE`

## 本地改动

- 依赖中的 `kcp` 改为 `../mhy-kcp` 本地路径，避免构建时解析未固定的 Git 分支。
- 删除上游 `src/main.rs` 示例二进制及仅供它使用的 `clap`、`anyhow` 依赖。
- `GameCommand` 分开保留 protobuf 头与包体，`try_new` 按 `header_len` 与 `data_len` 精确切分，并新增 `parse_header`；登录响应的发送时间改从包头读取。
- 新增 `GameSniffer::verify_login_seed(key_id, seed)`，按响应声明的密钥编号选择内置登录 RSA 私钥校验服务端种子，供上层确认登录响应可信。
- 新增 `keys/gi.json`（来源与固定修订见 `keys/README.md`），并通过 `EMBEDDED_INITIAL_KEYS` 编译期内嵌。
- 依赖的 `rsa` 由 0.9 升至 0.10：显式启用 `pkcs1v15` 特性，弃用的 `RsaPrivateKey` 别名改为 `PrivateKey`，两处解密改用固有方法 `pkcs1v15_decrypt`（与本仓 #121 的测试代码迁移一致）。注意 rsa 0.10 对无效填充采用隐式拒绝（返回合成明文而非错误），上层仍以种子长度为 8 字节筛选、并经后续命令解密校验确认。
