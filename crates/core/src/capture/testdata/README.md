# 内置抓包夹具

## 登录握手

`login_handshake.json` 是合成但完全按真实格式分帧的登录握手录制：以太网/IPv4/UDP 帧按捕获顺序保存为 Base64，包含握手请求、握手确认与一条 KCP 承载的登录响应。字段号来自公开的 7.2 `GetPlayerTokenRsp` 定义（见 `crates/core/src/capture/login.rs` 顶部链接），不是由被测解析器反向推导。

- 分发密钥使用 `vendor/auto-artifactarium/keys/gi.json` 中版本最高的内置密钥；测试通过 `DispatchKeys` 与 `LoginDecoder` 走真实的内嵌密钥加载路径。
- 登录响应含合成游戏 UID `800000001`、独立账号标识 `900000002`、密钥编号 `4`，并携带用 vendored 登录 RSA 私钥对合成种子 `123456789` 的加密结果。
- 登录响应的 protobuf 头含发送时间 `1700000000000`，用于覆盖包头与包体分离的帧解析。
- 不包含真实登录流量、认证令牌或账号数据。

重新生成：

```powershell
cargo run -p genshin-go-workbench --example generate_login_fixture
```

生成器从内置密钥表选择版本最高的密钥，按固定以太网/IPv4/UDP 与 KCP 分帧写入本文件。

## 库存与成就聚合

`recorded_inventory.json` 是在同一登录握手之后继续重放六条 KCP 数据帧的合成包序列：登录响应、两批物品（先武器后圣遗物，各带材料以越过条目阈值）、角色列表、成就列表与脱敏 `PlayerDataNotify`（仅含合成昵称与数值属性，`PROP_PLAYER_HCOIN=10015` 映射出 19,200 原石）。各数据帧使用互不相同的 command id 与任意外层字段号，用来验证识别器只依据结构特征；合成 `GUID` 以游戏 UID `800000001` 为高位，物品批次按 `GUID` 合并。`recorded_inventory_expected.json` 是人工核对过的 GOOD v3 期望导出，覆盖正式角色过滤、等级/突破/命座/天赋、武器精炼、圣遗物主词条与副词条聚合（主词条来自 `game-data-v2` 的 `mainProps`）、材料 GOOD 键聚合（来自 `materials`，并并入 `PlayerDataNotify` 的原石）、未激活词条、半进位取整及仅带有效完成时间戳的成就。

重新生成：

```powershell
cargo run -p genshin-go-workbench --example generate_capture_fixture
```

生成器只写入帧序列；期望导出需按 GOOD 语义人工维护。

## Oodle 压缩向量

`oodle/tiny_messages.ontv.gz` 是 Oodle Network 1 TCP 模式已知答案向量，来源为 [tawan475/irminsul](https://github.com/tawan475/irminsul) 的 `crates/auto-artifactarium/tests/data/oodle/tiny_messages.ontv.gz`（MIT，固定修订 `41e34808fcb7b7345ee8cf9514783b39c7c0c5c9`），由 Oodle SDK 2.9.16 对合成消息编码，不含真实抓包或账号数据。`capture::oodle_tests` 用它核验逐消息解压与 `GameSniffer` 字段 8 压缩包体通路。

## 跨运行时 golden 向量

`golden/` 保存从上述两份夹具解出的原始命令字节，作为 protobuf 运行时的跨实现参照：

- `login_header.bin`、`login_token_rsp.bin`：登录握手里的命令头（`PacketHead`）与登录响应包体。
- `recorded_item_weapons.bin`、`recorded_item_artifacts.bin`、`recorded_roster.bin`、`recorded_achievements.bin`、`recorded_player_data.bin`：库存夹具中两批物品、角色列表、成就列表与脱敏 `PlayerDataNotify` 的包体。

这些 `.bin` 由 rust-protobuf 运行时生成，测试用当前运行时解码并逐字段断言，因此能在更换运行时后证明线格式未变；同运行时再把同一对象编码回字节的 round-trip 不算验证。夹具变化后用以下命令重新生成：

```powershell
cargo test -p genshin-go-core --lib capture::golden -- --ignored
```
