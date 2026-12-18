---
name: capture-game-update
description: >-
  Troubleshoot and fix Genshin-Go built-in packet capture after a Genshin Impact
  client or server update. Use when login waits 300 seconds for a verified UID,
  the four sync categories are not saved, captured commands fail to decrypt or
  decompress (Oodle Network 1 / PacketHead field 8), protocol fields, command IDs
  or GetPlayerTokenRsp layouts move, capture fixtures/tests break, or the
  in-game injection proxy whitelist needs a verified offset refresh.
metadata:
  owner: genshin-go
  domain: builtin-packet-capture
  verified_with: "77ef2ba (Genshin Impact 7.3 capture adaptation)"
---

# 游戏版本更新后的内置抓包适配

面向后续 agent/开发者的独立操作手册：游戏更新后按本手册从现象定位到协议、Oodle 压缩、登录响应字段与回归验证，不依赖 7.3 会话上下文。先读 [ADR-0012](../../../docs/adr/0012-builtin-packet-capture.md) 的复用边界与 `GLOSSARY.md` 的术语（能力名是**内置抓包**，不是「内置扫描器」「进程内扫描」「游戏内代理」）。

## 边界与原则

- **先隔离复现，再改代码**：测试只用仓库夹具与隔离数据目录；不要指向真实 `%LOCALAPPDATA%\Genshin-Go`，不要从自动化流程启动真实游戏或运行真实安装器/卸载器。worktree 构建只能经 [dev-launch.ps1](../../../scripts/dev-launch.ps1) 启动，详见 [docs/dev-isolation.md](../../../docs/dev-isolation.md)。
- **vendored 协议边界**：`vendor/auto-artifactarium/protos/protos.proto` 是唯一协议源，字段号与消息形状必须按上游修订评审后同步，不能从游戏转储或第三方仓库随意重生成；详见 [protos/README.md](../../../vendor/auto-artifactarium/protos/README.md) 与 [VENDORED.md](../../../vendor/auto-artifactarium/VENDORED.md)。
- **不编造证据**：登录字段、偏移、类名、密钥都必须有上游 diff、夹具、测试或只读探针/实机记录支撑。未验证的注入偏移保持旧白名单并失败关闭。
- **不要只靠加长超时**：`SYNC_LIMIT` 的 300 秒只是等待上限，根因通常在解压、登录响应识别、字段迁移或抓包来源。

## 触发场景与现象

出现任一项即按本技能处理：

- 首页 300 秒后提示 `等待内置抓包数据超时（300 秒）`，常见附带 `部分结果：四类数据均未保存` 或只保存了部分类别（角色/武器/圣遗物/成就）。
- 首页阶段长期停在 `内置抓包 UID 未验证`（已握手但拿不到可信 UID），或 `未解密`、`未握手`、`数据未齐`。阶段定义与文案在 [diagnosis.rs](../../../crates/workbench/src/capture/sync/diagnosis.rs)。
- 日志出现 `compressed message did not decode; skipping later compressed messages until the next handshake`，或解压相关测试失败。
- 抓包相关单元/golden 测试失败：`capture::oodle_tests`、`capture::login::tests`、`capture::pipeline::tests`、`capture::golden`、`capture::sync::tests`。
- 上游 `auto-artifactarium` 发布 `Update for <版本>`，或 `GetPlayerTokenRsp`、`PacketWithItems`、`AvatarDataNotify` 等字段号/命令号发生变化。
- 仅注入路线异常：`SourceError::UnsupportedBuild`、agent 只读快照拒绝新客户端、`probe-game-offsets.ps1` PE/RVA 不匹配、`schema.rs` 与 `SUPPORTED_GAME_BUILDS` 不一致。这和包抓取失败是两条独立链路，不要混改。

## 快速判断（先看证据）

1. **记录版本与基线**：`git status --porcelain`；读客户端 `config.ini` 的 `[General] game_version`（通常是 `%ProgramFiles%\Genshin Impact\Genshin Impact Game\config.ini`）。当前注入侧 `SUPPORTED_GAME_BUILDS`、profile 与 `PINNED_GAME_BUILD` 都可能是 7.2.0，不代表抓包一定只支持 7.2；先分开看。
2. **读首页诊断与日志**：确认停在哪个阶段、`帧/解密命令/握手/UID` 计数、已保存类别和最近传输错误。超时诊断字符串由 `diagnosis.full` 生成并写入 debug 日志（搜索 `内置抓包超时诊断`）；`RUST_LOG=info` 下还可搜 `内置抓包按结构识别登录响应`、`内置抓包从命令头识别游戏 UID`、`decompressed`、`did not decode`。隔离运行时日志在 `<隔离数据目录>\logs`。
3. **先跑定向测试**：用仓库合成夹具复现，不依赖真实账号流量：
   ```powershell
   cargo test --locked -p genshin-go-core --lib capture::oodle_tests
   cargo test --locked -p genshin-go-core --lib capture::login::tests
   cargo test --locked -p genshin-go-core --lib capture::pipeline::tests
   cargo test --locked -p genshin-go-core --lib capture::golden
   cargo test --locked -p genshin-go-workbench --lib capture::sync::tests
   ```
4. **区分根因类别**：
   - 包已解密、握手已有，但 UID 一直未验证 → 优先查 Oodle 压缩的 `GetPlayerTokenRsp`、登录字段迁移、登录种子校验/密钥编号。
   - 握手后有命令但四类数据都不到 → 查压缩包体（字段 8）是否解不开、压缩流状态是否失步、数据包结构/命令号是否变化、是否需要打开游戏内成就界面。
   - `帧=0` / `解密命令=0` / `握手=0` → 先查监听未启动、UAC/pktmon、`GENSHIN_GO_CAPTURE_FIXTURE`、是否从启动器进入游戏并在本次启动后重新登录。
   - 日志出现 `No dispatch key found` 或 `Invalidated session key` → 查分发密钥表/登录握手，而不是盲目改字段。

## 排查与修复流程

### 1. 确认上游协议与结构来源

协议、密钥与数据表来源彼此独立，按各自固定修订升级：

| 产物 | 来源/当前记录 | 更新方式与检查 |
| --- | --- | --- |
| vendored 协议库 | 上游 `https://github.com/konkers/auto-artifactarium`；[VENDORED.md](../../../vendor/auto-artifactarium/VENDORED.md) 记录固定修订（7.3 为 `971b063d65e1ab8a6a411f25422c7a01d4af783c` `Update for 7.3`） | 对比上游新旧 `Update for <版本>` 修订的 `.proto`、命令号与登录/序列化改动；同步固定修订并保留本仓库本地改动（本地路径 `kcp`、移除示例二进制、`prost`/`wire.rs`、登录种子校验、`oodle.rs`、内嵌密钥）。 |
| protobuf 定义与生成物 | [protos.proto](../../../vendor/auto-artifactarium/protos/protos.proto) 是唯一协议源；[src/gen/protos.rs](../../../vendor/auto-artifactarium/src/gen/protos.rs) 由 `prost-build 0.14.6` + `protox 0.10.0`（纯 Rust，不依赖系统 `protoc`）生成入库 | 按 [protos/README.md](../../../vendor/auto-artifactarium/protos/README.md) 用临时工程生成并复制 `out/protos.rs`，保留文件头；日常构建不运行 codegen，不要把 codegen 依赖加回仓库。 |
| 登录分发密钥 | [keys/gi.json](../../../vendor/auto-artifactarium/keys/gi.json)（来源与固定修订见 [keys/README.md](../../../vendor/auto-artifactarium/keys/README.md)），键是数字协议版本、值是 4096 字节密钥 Base64；编译期内嵌为 `EMBEDDED_INITIAL_KEYS` | 密钥轮换可先放可执行文件旁 `keys/gi.json` 覆盖同版本密钥，缺失/损坏会回退内置表并告警；同步内置表时跑 `capture::login_keys` 测试。登录 RSA 私钥在 `keys/private_key_4.pem` / `private_key_5.pem`，由 `LOGIN_KEY_IDS` 选择。 |
| 挖包数据表 | `assets/game-data-v2.json` / `.deflate`，由 `genshin-data-gen pack` 从三源仓库生成并发布到 `game-data` 通道 | 上游三源每日自动检查与 `assets/` 更新由 `.github/workflows/update-game-data.yml` 与 `scripts/update-game-data.ps1`（支持 `-CheckOnly` / `-SelfTest` / `-NoPush`）负责；版本更新若新增物品/词条/技能/材料映射，按 [docs/game-data.md](../../../docs/game-data.md) 与 [docs/genshin-data-repository.md](../../../docs/genshin-data-repository.md) 校验、发布；缺映射通常是中文告警，不是解密失败。 |

取证工具：仓库内已有合成夹具与生成器（见 [crates/core/src/capture/testdata/README.md](../../../crates/core/src/capture/testdata/README.md)）；离线抓包样本可用 `crates/core/src/capture/pcap.rs` 的 pcap/pcapng 归一化能力。不要提交真实登录流量、认证令牌或账号数据到仓库。

### 2. Oodle 压缩（PacketHead 字段 8）

服务器从 7.3 起用 Oodle Network 1（TCP 模式）压缩部分服务器命令包体（包括登录响应 `GetPlayerTokenRsp` 与数据命令）。检查点：

1. **字段语义**：`PacketHead` 字段 8 是**解压后的长度**，不是压缩后长度。入口在 [src/lib.rs](../../../vendor/auto-artifactarium/src/lib.rs) 的 `COMPRESSED_LEN_FIELD = 8`、`compressed_len()` 与 `GameSniffer::decompress()`。
2. **解码器与边界**：纯 Rust 洁净室解码器在 [src/oodle.rs](../../../vendor/auto-artifactarium/src/oodle.rs)（`TcpDecoder`、`DICT_SIZE`、`MAX_RAW_LEN`、`DecodeError::{TooLarge, LongerThanRaw, Corrupt}`）。它按方向维护自适应流状态。
3. **调用顺序与状态**：
   - 每个方向（`PacketDirection::Sent` / `Received`）各有一个 `TcpDecoder`，放在 `decompressors: HashMap<PacketDirection, Option<TcpDecoder>>`。
   - 同一方向的消息必须按到达顺序解码，丢一条或错一条会让之后的流全部失步；`HandshakeRequested` 会清空双向 KCP、会话密钥与解压器，开启新连接的新流。
   - `receive_command` 在 XOR 解密、`GameCommand::try_new` 之后、`discover_login_seeds` / 上层 `parse_login_response` 之前调用 `decompress`；解压失败记 warn 并把该方向槽位置为 `None`（熔断），后续压缩消息跳过直到下次握手。不要为了「尽量拿到包」在失败后继续硬解。
   - 压缩在登录种子发现之前，所以 7.3 的压缩 `GetPlayerTokenRsp` 必须先成功解压，才能做 RSA 种子发现与字段校验。
4. **已知答案向量**：`crates/core/src/capture/testdata/oodle/tiny_messages.ontv.gz` 是 Oodle SDK 2.9.16 对合成消息编码的 ONTV（gzip）向量，来源与固定修订见 [testdata/README.md](../../../crates/core/src/capture/testdata/README.md)。`read_vectors()` 校验 `ONTV` 魔数、版本 1、字典大小、hash bits 与尾部无残留，再逐条比较 `sent`/`raw`。测试在 [oodle_tests.rs](../../../crates/core/src/capture/oodle_tests.rs)：
   - `decodes_oodle_known_answer_stream_to_the_last_message`：逐消息核验 `TcpDecoder::decode(&sent, raw_len)`，直到最后一条且至少包含压缩消息。
   - `sniffer_decompresses_compressed_commands_in_arrival_order`：构造 XOR + KCP 帧经 `GameSniffer` 验证字段 8 通路、`proto_data` 与 `data_len`，并验证握手请求后流被重置、首条消息仍能解码。
   加/换向量的前提是来源可追溯且为合成数据：更新 `.ontv.gz` 与 `TINY_MESSAGES` 后重跑上述测试；若手写合成帧，沿用 `feed`/`compressed_header`/`command_bytes` 风格，断言 `GamePacket::Commands` 与 `proto_data`。
5. **端到端压缩登录**：`capture::pipeline::tests::compressed_7_3_login_and_moved_data_fields_sync` 在 [pipeline/tests.rs](../../../crates/core/src/capture/pipeline/tests.rs) 构造压缩登录响应、压缩物品/角色/成就帧（`stored_compressed_frame` + `PacketHead` 字段 6/8），验证 UID、解密计数与四类导出/接收标志。任何 Oodle 或字段改动都要让它保持通过或补等价回归。

### 3. 协议字段、命令号与登录布局同步

7.3 实际变化（已落在 `77ef2ba`）与对应位置：

- `vendor/auto-artifactarium/protos/protos.proto`：`PacketWithItems.items` 列表字段 `2 → 14`；`AvatarDataNotify.avatar_list` 列表字段 `6 → 3`。同步后按 [protos/README.md](../../../vendor/auto-artifactarium/protos/README.md) 重生成 `src/gen/protos.rs`。
- `vendor/auto-artifactarium/src/lib.rs`：`CommandId` 中的 `AvatarDataNotify`（3249）与 `PlayerStoreNotify`（28546）随 7.3 修订核对。注意 [pipeline.rs](../../../crates/core/src/capture/pipeline.rs) 与 `matcher.rs` 的识别按结构阈值选择列表字段，不依赖命令号或外层字段号；这不意味着 `.proto` 与批量匹配辅助可以不同步，golden 与合成测试仍需按新字段号维护。
- [login.rs](../../../crates/core/src/capture/login.rs)：在 `REVIEWED_7_2` 之外新增 `REVIEWED_7_3`（uid 9、retcode 11、`server_rand_key` 253、key_id 551；常量 `V7_3_RETCODE_FIELD` / `V7_3_SERVER_SEED_FIELD` / `V7_3_KEY_ID_FIELD`）。`reviewed_layout()` 优先匹配已评审布局；未知版本回退 `parse_discovered_layout()`，只假设「可用内置 RSA 密钥校验的 base64 种子 + 唯一 UID 候选」，要求 `key_id` 与种子匹配。
- 命令头 `PacketHead.user_id` 是跨版本更稳定的 UID 来源：`header_uid()` 与 `Pipeline::observe_header()` 在登录响应字段迁移或首包丢失时仍可建立会话；若登录响应无法校验但命令头已有 UID，流水线会告警并继续处理数据，不要误把这种告警当致命错误。

同步步骤：

1. 从上游 `Update for <版本>` 修订或经评审的公开协议来源确认字段号/类型/命令号，只改必要项并更新 [VENDORED.md](../../../vendor/auto-artifactarium/VENDORED.md) 与 [protos/README.md](../../../vendor/auto-artifactarium/protos/README.md) 的记录。
2. 重新生成 `src/gen/protos.rs`，确认 `.proto` diff 最小且生成物只含生成方式差异。
3. 在 [login.rs](../../../crates/core/src/capture/login.rs) 为新布局加 reviewed 常量与测试（验证种子、key_id、非零 retcode 拒绝），保留旧布局与结构发现回退；不要删除已有版本兼容。
4. 夹具/golden 若受影响：登录握手用 `cargo run -p genshin-go-workbench --example generate_login_fixture` 重新生成；库存合成夹具用 `cargo run -p genshin-go-workbench --example generate_capture_fixture`；generated `.bin` 用 `cargo test -p genshin-go-core --lib capture::golden -- --ignored` 刷新。夹具字段号与说明同步更新到 [testdata/README.md](../../../crates/core/src/capture/testdata/README.md)，期望导出按 GOOD 语义人工维护，不能反向从被测解析器推导。
5. 需要新数据/工具时：上游修订 diff、评审过的 `.proto`、离线 pcap/合成帧足够定位协议问题；登录密钥更新走 `keys/gi.json` 与 RSA 密钥流程。真实抓包 dump 只作人工取证，不入库、不提交令牌。

### 4. 注入代理偏移（单独验证，保守白名单）

注入代理（`crates/agent` + `crates/proxy-protocol`）是独立的第一方游戏插件，不走 pktmon/协议解码。新版本通常**先修内置抓包，注入代理保持旧白名单**，直到拿到新客户端实机只读探针数据：

- 当前（截至 7.3 抓包修复）注入白名单仍是 `SUPPORTED_GAME_BUILDS = &["7.2.0"]`（[crates/proxy-protocol/src/lib.rs](../../../crates/proxy-protocol/src/lib.rs)），`PINNED_GAME_BUILD` / `PINNED_PE_TIMESTAMP` 与 [scripts/game-offsets.profile.json](../../../scripts/game-offsets.profile.json) 也是 7.2.0 / PE `0x6AD886FB`（[crates/agent/src/live/schema.rs](../../../crates/agent/src/live/schema.rs)）。
- 7.3 注入偏移尚未刷新：需要新客户端 dump 或实机只读探针数据。完整只读流程、脚本、偏移/单例/解码算法核对、固定话术与失败诊断见 [docs/agents/workflows/game-offset-refresh.md](../../../docs/agents/workflows/game-offset-refresh.md)；核心命令是管理员 PowerShell 下 `pwsh -NoProfile -File .\scripts\probe-game-offsets.ps1` 与 `pwsh -NoProfile -File .\scripts\verify-game-live.ps1`。
- 只有探针关键项、锚点与解码自检都通过，才可同时更新 `scripts/game-offsets.profile.json`、`schema.rs` 与 `SUPPORTED_GAME_BUILDS`，并跑 `cargo test --locked -p genshin-go-agent --lib pinned_offsets_match_profile_and_allowlist`。三方不一致会被单元测试拦截；未验证前保持失败关闭（只读降级、不伪造角色/圣遗物/UID/场景/队伍数据）。
- 不要用旧偏移强读新进程、不要编造混淆类名/偏移、不要把抓包适配和注入白名单放宽混在一个未验证提交里。

### 5. 回归测试、真机复验与交付

开发中可先跑 `./scripts/check-static.ps1`（格式、零宽字符、架构边界、隔离、版本同步、文档链接）与 `./scripts/check-windows.ps1 -Fast`（仅 Clippy + `cargo test --lib`；不覆盖静态/NSH）。合并前全量只跑一次 `./scripts/check-windows.ps1`，长跑前看 `./scripts/target-usage.ps1`。**全量检查必须串行**：确认没有其他 worker 正在跑唯一全量后再启动，不要并行起第二个完整 `check-windows.ps1`；需要隔离 NSH 阶段时只能用脚本自带的 `-OnlyNsh -ParallelNsh`。

自动化验证清单：

- [ ] `cargo test --locked -p genshin-go-core --lib capture::oodle_tests`（含已知答案向量与字段 8 通路/握手重置）。
- [ ] `cargo test --locked -p genshin-go-core --lib capture::login::tests`（旧/新 reviewed 布局、结构发现、种子/key_id、命令头 UID）。
- [ ] `cargo test --locked -p genshin-go-core --lib capture::pipeline::tests`（含 `compressed_7_3_login_and_moved_data_fields_sync` 与 `recorded_fixture_exports_known_good`）。
- [ ] `cargo test --locked -p genshin-go-core --lib capture::golden` 与 `cargo test --locked -p genshin-go-workbench --lib capture::sync::tests`（四类数据落库与超时/取消/退出保留）。
- [ ] `./scripts/check-static.ps1`、`./scripts/check-windows.ps1` 全绿；`cargo fmt --check` 和 Clippy 零警告。
- [ ] `docs/validation/issue-<编号>.md` 记录实际验证日期、版本、执行命令、输出与未验证项；未做真机就明确写「未实机验证」，不要预设勾选。

真机复验（由操作者/老板在隔离数据目录完成，自动化 worker 不直接启动真实游戏/真实用户实例）：

- 用隔离构建启动（例如 worktree 的 `./scripts/dev-launch.ps1 -DataDir <临时目录>`），确认数据目录不在真实 `%LOCALAPPDATA%\Genshin-Go` 下。
- 首页点「普通启动」（若验证注入联动则点「启动游戏（已启用注入）」），确认内置抓包自动完成登录、UID 校验与四类数据保存；成就未到齐时按提示打开一次游戏内成就界面。核对首页没有「四类数据均未保存」、日志没有解压失败告警。
- 注入路线单独按 `game-offset-refresh.md` 跑探针/live 验证，并记录「启动游戏（已启用注入）」实际结果；未拿到 7.3 只读探针数据前不要宣称注入已适配。
- 全量通过后按 [issue-tracker.md](../../../docs/agents/issue-tracker.md) 本地合并 `main` 并推送（必要时用 SSH/HTTPS 凭据命令），回写验证记录。

## 完整示例：原神 7.3 抓包超时修复（`77ef2ba`）

**现象**：7.3 更新后内置抓包停在 `UID 未验证` 并等满 300 秒；服务器用 Oodle Network 1（TCP）压缩了 `GetPlayerTokenRsp` 和数据命令，旧 vendored 解析库无法解压，拿不到登录种子/会话密钥，同时协议字段已迁移。

**实际修复**：

1. [VENDORED.md](../../../vendor/auto-artifactarium/VENDORED.md) 将 `auto-artifactarium` 固定修订从 `7dafbf0af0bfece23e46382dd3f991d39a5436ac` 更新为 `971b063d65e1ab8a6a411f25422c7a01d4af783c`（`Update for 7.3`），记录 `PacketWithItems`、`AvatarDataNotify` 字段与命令号变化。
2. [src/oodle.rs](../../../vendor/auto-artifactarium/src/oodle.rs) 从 `tawan475/irminsul`（固定修订 `41e34808fcb7b7345ee8cf9514783b39c7c0c5c9`，MIT）移植洁净室 Oodle Network 1 TCP 解码器；[src/lib.rs](../../../vendor/auto-artifactarium/src/lib.rs) 增加 `COMPRESSED_LEN_FIELD = 8`、按 `PacketDirection` 维护 `TcpDecoder`、握手请求清空解压器、解码失败熔断该方向，并在登录种子发现前解压。
3. `protos/protos.proto` 同步 `PacketWithItems.items = 14` 与 `AvatarDataNotify.avatar_list = 3`，按 [protos/README.md](../../../vendor/auto-artifactarium/protos/README.md) 重生成 `src/gen/protos.rs`。
4. [login.rs](../../../crates/core/src/capture/login.rs) 增加 `REVIEWED_7_3`（retcode 11、server seed 253、key_id 551），保留 7.2 reviewed 布局与 RSA 种子结构发现回退。
5. 新增回归：[oodle_tests.rs](../../../crates/core/src/capture/oodle_tests.rs)（ONTV 已知答案向量、到达顺序、握手后流重置）与 `pipeline/tests.rs` 的 `compressed_7_3_login_and_moved_data_fields_sync`（压缩登录响应 + 7.3 字段布局的四类同步），夹具说明与 `.ontv.gz` 记入 [testdata/README.md](../../../crates/core/src/capture/testdata/README.md)。
6. 注入代理未在同一提交放宽白名单：7.3 只读探针/dump 数据尚未拿到，`SUPPORTED_GAME_BUILDS` 仍保守停在 7.2.0，失败关闭。

**验收命令**：上述定向测试 + `./scripts/check-windows.ps1` 全量通过；真机复验按隔离数据目录操作手册执行并记录到对应 validation 文档。

## 常见坑与边界

| 坑 | 正确做法 |
| --- | --- |
| 把 `PacketHead` 字段 8 当压缩长度 | 它是解压后长度；压缩后字节数来自 `GameCommand` 的 `data_len`/包体切片。`compressed_len()` 读字段 8 传给 `TcpDecoder::decode(sent, raw_len)`。 |
| 两个方向共用一个解压器，或乱序/丢包硬解 | 按 `PacketDirection` 各自维护 `TcpDecoder`；同方向必须按到达顺序解码。丢失一条消息后流已失步，应让熔断生效并在新握手上重置。 |
| 解压失败后继续尝试后续压缩包 | 失败方向置 `None` 并跳过压缩消息直到下次 `HandshakeRequested`；不要绕过熔断，否则日志噪音和错误包更多。 |
| 先做种子发现/字段解析再解压 | `receive_command` 必须先 `decompress`，再 `discover_login_seeds`；否则 7.3 压缩登录响应必然找不到种子。 |
| 看到 300 秒超时就只改 `SYNC_LIMIT` | 先读阶段与日志定位是监听、解密、握手、UID 还是数据未齐；300 秒只是症状。 |
| 以为四类数据总是一次到达 | 成就列表往往需要打开一次游戏内成就界面才推送；武器/圣遗物也常分批到达并按 GUID 合并，`Received` 区分「未到」与「到达但为空」。 |
| 迁移字段后只改匹配器 | `matcher` 确实按结构阈值识别，不依赖命令号/外层字段号，但 `.proto`、生成物、golden、合成夹具与批量解析辅助仍需同步，测试必须覆盖新字段布局。 |
| 用游戏转储随意重生成协议 | `protos.proto` 是 vendored 评审边界；只接受上游修订/评审过的协议变更，并按 `protos/README.md` 固定版本工具生成。 |
| 登录密钥编号与种子不匹配 | `verify_login_seed(key_id, encrypted)` 必须按响应声明的 `key_id` 选择内置 RSA 密钥；`keys/gi.json` 是 XOR 分发密钥表（4096 字节 Base64），不是 RSA 种子。 |
| 结构发现误把时间戳当 UID | 结构发现只接受 1e8..u32::MAX 的 varint 并优先 9 位 UID，多候选时拒绝而非猜；新增 reviewed 布局才是更稳的路径。 |
| 把注入白名单和抓包修复合在一起 | 两者独立：抓包修好不代表 7.3 内存偏移可用。注入必须等只读探针/live 验证，三方偏移同步且保守失败关闭。 |
| 修改游戏数据表相关硬编码 | 主词条/材料映射只能来自 `assets/game-data-v2.json` 的 `mainProps`/`materials`；`scripts/check-static.ps1` 会拒绝硬编码 ID，更新走 `genshin-data-gen`。 |
| 直接跑 `cargo run` / 默认数据目录 / 真实游戏实例 | worktree 只用 `./scripts/dev-launch.ps1`；测试用夹具与隔离目录；不启动真实游戏或真实安装器/卸载器（见 [docs/dev-isolation.md](../../../docs/dev-isolation.md)）。 |
