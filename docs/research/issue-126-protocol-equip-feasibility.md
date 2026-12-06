# #126 协议层换装可行性调研

调研日期：2026-12-06。对象：国服官服原神 `7.2.0` 客户端（`YuanShen.exe`，PE `TimeDateStamp=0x6AD886FB`）与当前仓库的启动器、第一方代理、内置抓包和 `vendor/` 协议代码。

> 安全声明：本轮只做代码阅读、公开协议资料交叉核对和离线分析。没有向真实账号发送任何换装请求，没有调用 `WriteProcessMemory`、没有创建远程线程、没有注入新 DLL、没有修改游戏内存，也没有修改账号数据；没有让启动器或游戏向第三方服务发起运行期连接，协议资料仅通过公开网页读取。文中引用的 7.2 协议定义来自公开的第三方私服/协议仓库，已标注为外部证据；它们不是官方客户端行为证据，真机发包前必须用国服客户端抓包复核。

## 结论先行

- **协议本身存在且字段已能确定**：换装请求是 `WearEquipReq`，响应是 `WearEquipRsp`，服务端确认装备变化还会下发 `AvatarEquipChangeNotify`。7.2 的请求只有两个字段：角色实例 GUID 与圣遗物实例 GUID；没有部位、锁定、来源标记或每件序号字段。
- **但 7.2 在当前仓库与当前安全边界内不能直接实现发包**：仓库没有 `WearEquipReq` 的协议定义，也没有 7.2 的命令号/字段号映射；内置抓包只能解密和解析，不能拥有游戏自己的 KCP 会话、发送序号和 UDP socket；相对可审计的发送方式是在游戏进程内调用客户端自己的网络发送入口，而当前 7.2 只读扫描仍未找到该入口。
- **判定：协议层路线「有条件可行，当前不可实施」**。它并没有消除 #125 的核心难点，只是把「找换装 UI 调用入口」换成了「找网络发送入口 + 每版本协议注册表」。在当前证据下继续写代码只能靠猜测 7.2 的命令号、字段号和发送函数，违反 ADR-0013 的「不猜测接口」原则。
- **治理前置条件未满足**：#76 的用户故事 47 与 ADR-0013 明确把「伪造服务器换装请求」列为不采用方案。要走 #126，必须先由老板明确废止或修订该决策，并接受账号风险；否则不应实现。
- 建议：#126 保持 open，先按本文第 7 节的离线验证方案确认国服 7.2 的命令号与字段，再由老板决定是否投入「进程内网络发送入口」的逆向与真机验证预算。若只想尽快让 #85 闭环，优先级更高的仍是 #125 的客户端内部换装入口，而不是协议层。
- **明确回答：当前不可行**。需要的前提是：老板修订 ADR-0013/#76 并授权协议层路线、用国服 7.2 抓包确认 CmdId/字段、完成进程内发送入口的只读逆向与反汇编确认、提供测试账号与可回滚的真机窗口。四项缺一不可。

## 1. 协议、命令与字段

### 1.1 仓库内证据：没有换装请求定义

逐一核对了仓库内被 issue 点名的三处来源：

| 来源 | 实际内容 | 是否包含换装请求 |
|---|---|---|
| `mihoyo-api-sdk`（`uigf-mihoyo` git 依赖） | 米游社/账号 HTTP API、QR 登录、签到、DS 签名；`SCOPE.md` 明确只定义 HTTP 路由与认证头 | 否 |
| `vendor/mhy-kcp` | 通用 KCP 的 Rust 翻译；只做 KCP 分段收发，不含游戏协议、XOR、会话密钥或校验和算法 | 否 |
| `vendor/auto-artifactarium` | 内置抓包的解密与解析库；`protos/protos.proto` 只有 `PacketHead`、`Item`、`Equip`、`Reliquary`、`AvatarInfo`、`AvatarDataNotify`、`PacketWithItems` 等只读消息 | 否 |

`vendor/auto-artifactarium/src/lib.rs` 里只硬编码了两个命令号：`AvatarDataNotify = 20143`、`PlayerStoreNotify = 20892`。仓库没有 7.2 的完整命令号表，也没有 `WearEquipReq` 的字段号。`src/capture/login.rs` 的登录响应解析只覆盖 `GetPlayerTokenRsp` 的字段号；`src/capture/pipeline/` 只识别物品、角色、成就结构。因此，**issue 设想的「从仓库已有代码里直接找出换装协议」在当前仓库并不成立**。

### 1.2 7.2 外部证据：`WearEquipReq` / `WearEquipRsp`

公开的 7.2 私服 AstaPS 带有由客户端协议生成的 Java 类与 `.proto` 源文件。其 7.2 定义如下（`src/main/proto/WearEquipReq.proto`、`WearEquipRsp.proto`、`AvatarEquipChangeNotify.proto`）：

```proto
message WearEquipReq {
  uint64 avatar_guid = 8;
  uint64 equip_guid = 4;
}

message WearEquipRsp {
  uint64 equip_guid = 5;
  int32 retcode = 6;
  uint64 avatar_guid = 9;
}

message AvatarEquipChangeNotify {
  SceneWeaponInfo weapon = 15;
  SceneReliquaryInfo reliquary = 8;
  uint64 equip_guid = 11;
  uint64 avatar_guid = 10;
  uint32 item_id = 9;
  uint32 equip_type = 12;
}
```

同一仓库的 `src/main/java/emu/grasscutter/net/packet/PacketOpcodes.java` 给出 7.2 命令号：

| 消息 | 7.2 CmdId | 7.1 CmdId（同文件注释） |
|---|---:|---:|
| `WearEquipReq` | 126 | 26671 |
| `WearEquipRsp` | 2481 | 20967 |
| `AvatarEquipChangeNotify` | 5724 | 24582 |

对 issue 里列出的字段逐项回答：

- **角色 GUID**：`WearEquipReq.avatar_guid`（字段 8）。
- **实例 GUID**：`WearEquipReq.equip_guid`（字段 4）。
- **部位**：请求里没有。服务端从 `equip_guid` 对应实例的 `item_id` 推导部位；响应/通知里也不回传部位，只回传 `equip_guid`、`avatar_guid`、`item_id`、`equip_type`。
- **锁定/来源标记**：请求里没有。锁定状态由 `SetEquipLockStateReq` 单独维护；来源/穿戴状态由服务端决定并下发给客户端。
- **序号**：消息体里没有。请求序号在 `PacketHead.client_sequence_id`，KCP 层还有自己的序列号；它们属于传输层，不属于 `WearEquipReq`。
- **服务端返回**：`WearEquipRsp.retcode = 0` 表示接受；非 0 是错误码。真正的装备状态变化通过 `AvatarEquipChangeNotify`（或重新登录后的角色/背包数据）确认。`WearEquipRsp` 本身不含逐件结果，逐件结果需要由调用方按 GUID 关联请求与通知/快照。
- **空位**：空位不发送任何请求；不要用 `TakeoffEquipReq` 清空部位，否则会违背 #126「空位保留原装备」的语义。

证据等级：这是**第三方 7.2 私服的协议生成物**，与 7.1 公开客户端 dump 的命令命名、字段命名一致，字段数级和 7.2 客户端版本吻合，属于高置信度外部证据；但它不是国服 7.2 官方客户端的抓包证据。国服真机发包前必须用第 7 节的抓包方案复核 CmdId 126 与字段 8/4。

### 1.3 字段号和命令号按版本漂移，不能硬编码

同一协议在 6.x 公开客户端 dump 中的定义完全不同。`aeolira/genshin-protocol` 的 6.6.0 目录（文件头标注 `OSRELWin6.5.0`）给出：

| 消息 | 6.x 字段号 | 6.x CmdId | 7.2 字段号 | 7.2 CmdId |
|---|---|---:|---|---:|
| `WearEquipReq` | `avatar_guid=9`、`equip_guid=2` | 25796 | `avatar_guid=8`、`equip_guid=4` | 126 |
| `WearEquipRsp` | `retcode=4`、`avatar_guid=10`、`equip_guid=11` | 29365 | `equip_guid=5`、`retcode=6`、`avatar_guid=9` | 2481 |

结论：

1. **协议名稳定，字段号和命令号不稳定**。issue 里「协议层更稳」的前提只对「消息语义」成立，对「可执行映射」不成立。
2. 每次客户端升级都必须重新确认 7.x 的 CmdId 与字段号；硬编码 6.x 或 7.1 的值会把请求发成另一种消息，轻则 retcode 错误，重则断线/风控。
3. 公开的 7.1 逆向仓库 `RinoPaw/Genshin-Reverse` 也印证了这一点：7.1 有 4,896 个已闭合的 CmdId，但只有 6 个有语义名；每条 CmdId 与 IL2CPP 类型、注册槽位一一绑定。协议层实现必须自带「按构建版本钉死」的注册表，不能靠消息名猜命令号。

## 2. 发包前提：会话、密钥与校验

### 2.1 传输层结构

结合仓库 `vendor/auto-artifactarium` 与公开的 7.0 传输分析，游戏流量大致是：

```text
UDP 22101/22102
  -> 20 字节握手 / KCP 分段
  -> KCP 重组（conv 之后的 4 字节自定义字段被 mhy-kcp 跳过，公开分析认为是校验和）
  -> 整条消息 XOR 解密（dispatch key，之后是 session key）
  -> 游戏帧：0x45 0x67 / command_id / header_len / data_len / protobuf / 0x89 0xAB
  -> PacketHead + 消息体
```

`vendor/auto-artifactarium/src/crypto.rs` 说明了两级密钥：

- **dispatch key**：按协议版本号索引，`gi.json` 内嵌 4,096 字节表；`lookup_initial_key` 用 `bytes[0..2] ^ 0x4567` 选版本。
- **session key**：登录响应里的 `server_rand_key` 用内置 RSA 私钥解出 `server_seed`；客户端种子 `client_seed` 与 `server_seed` 异或后经 MT64 生成 512×8 字节密钥。抓包侧通过 `sent_ms` 附近的暴力搜索恢复 `client_seed`（`bruteforce` / `guess`）。

`vendor/mhy-kcp/src/kcp.rs` 只解析 KCP，不做加密；`reformat_kcp_segments` 明确跳过每段的 `data[i+4..i+8]`，即游戏自定义的 4 字节字段。公开 7.0 传输分析把该字段描述为 XXH3-64 截断到 32 位的负载校验和。仓库没有该校验和的实现，也没有任何发送侧 KCP 状态机。

### 2.2 内置抓包能拿到什么

内置抓包可以拿到：

- 完整 UDP 帧与双向方向（`src/capture/pcap.rs`、`connection.rs`）。
- dispatch key（内嵌 + `keys/gi.json` 覆盖）。
- 登录响应中的 `server_seed`，以及由 `sent_ms` / `client_seed` 恢复出的 session key。
- 解密后的 `PacketHead`（`user_id`、`client_sequence_id`、`sent_ms` 等）与明文消息体。
- 角色、背包、成就等只读数据的结构。

内置抓包不能拿到：

- 游戏进程的 UDP socket 句柄、KCP 控制块（`conv`、`snd_nxt`、`snd_una`、窗口、重传队列）。
- 在不打断游戏的前提下「借用」该 KCP 会话发送一条新消息的能力。
- 客户端当前 `client_sequence_id` 的下一个可用值（只能观察历史值，不能安全抢写）。

因此，**内置抓包是观测工具，不是发送工具**。它可以用来验证协议和结果，但不能把 launcher 变成游戏会话的第二个发送端。

### 2.3 启动器能否独立建立会话

不能以可接受的方式独立建会话：

- 独立建会话需要游戏登录令牌/`GetPlayerTokenReq` 级别的凭据，而不是米游社授权；这已经越过「不绕过米哈游授权、不伪造登录」的边界。
- 同一账号重复登录会与正在运行的游戏会话冲突，服务端通常会踢掉旧会话；这会直接打断玩家正在进行的游戏。
- 即使拿到令牌，也要自己实现 KCP 握手、校验和、序号、XOR、`PacketHead` 服务字段与心跳；这不是「复用现有 `mhy-kcp`」能完成的，且任何字段不匹配都会被服务端拒绝或断线。

结论：**必须复用游戏自身的 KCP 会话与密钥**；而要在不破坏会话的前提下发送，唯一合理位置是游戏进程内的客户端网络发送入口。

### 2.4 时间戳、序号与签名

- **时间戳**：`PacketHead.sent_ms` 存在，登录阶段用于推导 `client_seed`；请求本身也带发送时间。没有发现服务端对每条请求做严格时间窗校验的公开证据，但不能假设没有。
- **序号**：`PacketHead.client_sequence_id` 与 KCP 序列号都存在。KCP 是可靠传输，序号必须由会话状态机递增；手工构造必须与游戏自己的 `snd_nxt` 一致，否则会触发重传、乱序或断线。
- **签名**：在仓库代码、7.0 传输分析和 7.2 私服协议代码中，**没有发现每请求 HMAC/签名**。请求的完整性和身份绑定主要来自 session key、KCP 校验和、`client_sequence_id`、`user_id`/`user_session_id` 以及服务端会话状态。官方服务端是否还有额外校验（客户端完整性、行为风控、频率限制）无法从公开代码确认。
- **结论**：不是「有签名所以不能发」，而是「没有会话状态和正确序号就不能安全发」。这比签名更难绕过，也更不适合在 launcher 侧伪造。

## 3. 当前 7.2 客户端的只读证据

`#125` 已在管理员权限下对运行中的国服 7.2.0 做过只读扫描。当前快照头：

```text
pid=29920 base=0x7FF709B40000 pe=0x6AD886FB
type_defs=89746 unique_classes=123454 methods=25924
class_matches=358 method_matches=2 field_matches=14
```

与协议发送直接相关的结论：

- `NetworkManager` 类可读出字段 `WaitSendList`，但 `klass+0x98` 方法表为 **0 个方法**；无法从方法表定位 `Send` / `SendPacket`。
- 名称过滤只命中两个方法：`Miscs.SelectEquipTargets`（`YS+0x131C4640`）与 `Miscs.GetAvatarEquipPattern`（`YS+0x131E86D0`），已由离线反汇编证明是只读筛选/字符串构造，不是发送入口。
- `PlayerModule`（`HBIJFOJIFAH`）只有 1 个方法，是按 `u16` 分派约 200 个分支的通知分发器，没有找到换装请求发送路径。
- 圣遗物相关 UI 类（`MonoRelicSelectEquipDialog` 等）方法表仍为 0，无法从 UI 回调追到网络层。

也就是说，协议层路线并没有绕开 #125 的核心问题：**仍然需要一个可确认的进程内代码入口**，只是目标从「装备写入函数」换成了「网络发送函数」。目前连 `NetworkManager` 的方法表都不可读，不能安全地调用任何候选入口。

## 4. 风控与封号风险评估

分三层看：

1. **协议层本身**：如果请求是通过游戏自己的会话、用正确的 session key、正确的 KCP 序号和校验和发出，服务端看到的是一条格式正确的客户端请求，与玩家在游戏内点击「装备」在协议层没有本质区别。协议层不会因为「不是 UI 触发」而必然拒绝。
2. **注入与自动化层**：第一方代理本身已经是注入 DLL；再增加自动发送请求，会把风险从「只读插件」提升为「自动执行游戏操作」。这属于修改客户端/自动化行为，通常违反游戏服务条款；服务端或反作弊可能通过行为频率、操作时序、客户端完整性或注入检测发现。**不能承诺不封号**。
3. **数据层**：错误角色 GUID/实例 GUID 可能导致装备转移、部分成功或非预期部位变化；如果实现重试风暴或并发写入，风险更高。必须有穿戴前快照、逐件结果、失败即停、可回滚（换回原装备）和明确超时。

结论：

- 协议层不会引入「消息格式必然被拒」的问题，但**不能消除账号风控风险**。
- 任何真机发送都必须使用老板明确同意的测试账号/测试窗口，并准备原装备回滚；不应在主账号上首次试验。
- 连续失败、异常 retcode、断线、反作弊提示都应立即停止，不自动重试。

## 5. 可行性判断

| 维度 | 判断 | 依据 |
|---|---|---|
| 协议语义与字段 | **可行，高置信度** | 7.2 私服生成 proto + 命令号；6.x dump 交叉验证同名消息 |
| 7.2 国服命令号/字段号 | **需要真机抓包确认** | 当前仓库没有 7.2 映射；第三方数据不是官方客户端证据 |
| 复用游戏会话发送 | **必须，但当前无入口** | 内置抓包不拥有 socket/KCP 状态；`NetworkManager` 方法表为 0 |
| 启动器独立建会话 | **不可行/不可接受** | 需要游戏登录令牌、会踢会话、越过授权边界 |
| 安全实现 | **当前不可实施** | 没有已验证的发送入口；猜接口违反 ADR-0013 |
| 治理授权 | **未满足** | #76 用户故事 47 与 ADR-0013 明确不采用该路线 |

因此，**不是「协议不存在」，而是「协议存在但当前无法在不猜测、不冒险的前提下落地」**。在这种状态下写产品代码，只会得到一个基于第三方 7.2 命令号、没有真实发送路径的「假实现」，比继续 fail-closed 更危险。

## 6. 实现方案与工作量估计

### 方案 A：进程内调用客户端网络发送（若老板授权，推荐）

目标：在代理内构造 `WearEquipReq`，交给客户端自己的网络层序列化、加密、KCP 分片和发送；监听 `WearEquipRsp` / `AvatarEquipChangeNotify`，按 GUID 关联逐件结果。

步骤：

1. **按 7.2 构建钉死协议注册表**：从客户端 IL2CPP 元数据/注册槽位恢复 `CmdId 126 -> WearEquipReq 类型`，确认字段 8/4；同时确认 `2481 -> WearEquipRsp` 和 `AvatarEquipChangeNotify` 的 CmdId。可用 #125 已有的类型定义表/运行时类型表读取代码扩展，参考 7.1 `Genshin-Reverse` 的 registry 方法。
2. **定位网络发送入口**：从 `NetworkManager` 实例、`WaitSendList` 字段、KCP/加密调用链或 `WSASend` 调用栈反推通用发送函数；用离线反汇编确认参数、调用约定、线程要求，不猜测。
3. **构造消息**：优先调用客户端自己的 protobuf 类型/序列化器；如果只能字节级构造，必须用真实抓包比对字节布局。
4. **响应关联**：按 `avatar_guid` + `equip_guid` 关联 `WearEquipRsp` 与 `AvatarEquipChangeNotify`；retcode 非 0 映射为逐件失败原因；超时明确失败，不重试。
5. **接入 `agent/src/source.rs` / `wear.rs`**：保留现有角色/实例/部位/指纹校验，只把 `equip` 从 fail-closed 换成已验证的发送调用；空位不发送，缺失/指纹不符跳过。
6. **离线测试**：请求/响应编解码、错误码映射、超时、部分成功、断管、未验证构建 fail-closed。
7. **真机验证**：单账号、单部位、可回滚；确认 retcode 0、通知、重登持久。

工作量粗估（不含老板真机窗口）：

| 工作 | 估计 |
|---|---:|
| 7.2 国服抓包复核 CmdId 126 / 字段 8/4 | 0.5–1 天 |
| 7.2 协议注册表与消息类型恢复 | 3–5 天 |
| 网络发送入口定位与离线反汇编确认 | 3–5 天 |
| 代理侧构造/发送/响应关联/接入 | 2–3 天 |
| 离线测试 + 全量检查 | 1 天 |
| 真机验证与回滚记录 | 0.5–1 天 |
| **合计** | **约 10–15 个工程日**（不确定性高） |

风险：中高。主要不确定性在「发送入口是否可稳定定位」和「官方服务端是否接受非 UI 触发的请求」。

### 方案 B：启动器侧独立 KCP 会话（不推荐）

需要游戏登录令牌、独立 KCP 状态机、XXH3 校验和、会话密钥、心跳与重连；会与游戏会话冲突，且越过「不伪造登录/不复用他人会话」的边界。**不建议投入。**

### 方案 C：保留 #125 内部换装入口，协议层只做验证（推荐作为替代）

- 继续用客户端内部换装调用执行写入（#125 的方向），不改变 ADR-0013。
- 用内置抓包观察手动换装产生的 `WearEquipReq`/`WearEquipRsp`/`AvatarEquipChangeNotify`，作为「服务端确实接受」的验证信号和回归基线。
- 这条路线不新增发送能力，风险最低；缺点是仍要解决 #125 的入口定位。

## 7. 离线与真机验证方案（本轮不发送）

### 7.1 离线确认国服 7.2 协议（不需要发包）

1. 老板正常启动游戏并开启内置抓包，手动在游戏内给一个角色换一件圣遗物；只做人工操作，不由启动器发送任何请求。
2. 用 `%TEMP%` 下的 pcapng 快照，经现有 `GameSniffer` + `DispatchKeys` 解密，导出该时段所有 CmdId 与 `PacketHead`。
3. 在换装前后各取一次角色/背包快照；找到「装备归属发生变化」的那条 C2S 命令：
   - 预期 CmdId 为 126（以实际抓包为准）；
   - body 只含两个 varint 字段，字段号 8 和 4，值分别等于目标角色 GUID 和圣遗物 GUID；
   - 紧随其后应有 `WearEquipRsp`（CmdId 2481，retcode 0）和/或 `AvatarEquipChangeNotify`。
4. 如果实际 CmdId 或字段号与本文不同，以国服 7.2 抓包为准，并更新本文；**不要**按第三方值直接实现。

### 7.2 真机发送门槛（本轮不执行）

只有同时满足以下条件才允许测试：

- 老板明确同意，并指定测试账号/测试窗口；
- 已记录目标角色、五个部位当前装备、实例 GUID、指纹到临时备份；
- 已准备回滚：把原装备换回同一角色；
- 只换一个部位、只对当前角色、只发一次；
- 失败/异常 retcode/断线/反作弊提示立即停止，不重试；
- 成功后重新登录，确认装备仍在新角色/新部位；
- 全程不联网到第三方、不修改账号数据。

### 7.3 与 #126 验收项的对应

| #126 验收项 | 本轮状态 |
|---|---|
| 调研结论：协议名、字段、会话前提、风控、可行性 | 本文完成 |
| 真机手动穿戴到当前角色与另一名角色，重登持久 | 未执行，需老板窗口 |
| 空位不发送；缺失/指纹不符跳过并报告 | 已有离线框架（#85），协议实现后复用 |
| 场景/队伍自动换装通过协议生效 | 未执行，依赖发送入口 |
| 失败返回明确原因，不崩溃、不留半更新，有回滚 | 方案已写，未实现 |
| 协议与字段、验证步骤记录进 `docs/validation/` | 见 `docs/validation/issue-126.md` |

## 8. 需要老板/协调者决定的事项

1. **是否修订 ADR-0013 / #76**：当前 ADR 明确不采用「伪造服务器换装请求」；#126 要落地必须先有新的决策记录，否则实现会与权威规格冲突。
2. **是否接受残余账号风险**：协议层不能承诺不封号；是否用测试账号、是否允许自动发送。
3. **是否投入逆向预算**：方案 A 约 10–15 个工程日，且发送入口定位有不确定性；如果不投入，建议走方案 C，把协议层限定为验证工具。
4. **是否先做离线抓包确认**：这一步只需要老板手动换一件圣遗物，不发送任何请求，却能消除 7.2 CmdId/字段号的最大不确定性。

## 附录：证据索引

仓库内：

- `vendor/auto-artifactarium/protos/protos.proto`：只有只读消息，无 `WearEquipReq`。
- `vendor/auto-artifactarium/src/crypto.rs`：dispatch key、server seed、session key 推导。
- `vendor/auto-artifactarium/src/kcp.rs`：KCP 分段与每段 4 字节跳过。
- `vendor/mhy-kcp/src/kcp.rs`：通用 KCP，无游戏加密/校验和。
- `src/capture/login_keys.rs`、`src/capture/login.rs`：内置抓包密钥与登录响应解析。
- `src/capture/pipeline/`：只读物品/角色/成就匹配。
- `agent/src/live/wear.rs`、`agent/src/source.rs`：当前 fail-closed 穿戴接口与逐件校验。
- `docs/validation/issue-125.md`：7.2 只读扫描与反汇编结论。
- `docs/adr/0013-read-only-core-and-first-party-agent.md`、GitHub #76：明确不采用伪造服务器请求。

外部（仅作交叉核对，不是官方客户端证据）：

- AstaPS 7.2.0：`src/main/proto/WearEquipReq.proto`、`WearEquipRsp.proto`、`AvatarEquipChangeNotify.proto`；`src/main/java/emu/grasscutter/net/packet/PacketOpcodes.java`（`WearEquipReq = 126`、`WearEquipRsp = 2481`）。
- `aeolira/genshin-protocol` 6.6.0 `Deobfuscated.proto`（文件头 `OSRELWin6.5.0`）：6.x 的 `WearEquipReq` 字段 9/2、CmdId 25796；用于证明版本漂移。
- `RinoPaw/Genshin-Reverse` 7.1.0 `registry/registry.csv`：4,896 个 CmdId、按构建版本闭合的类型注册表，只有少量语义名。
- `owomocha/genshin-7.0-local-re-devkit/docs/protocol.md`：KCP/握手/XOR/校验和的分层说明（7.0 目标，方法可参考）。
- 当前客户端只读扫描：`%TEMP%\genshin_go_wear_entry_scan.txt`（PE `0x6AD886FB`，`NetworkManager` methods=0）。
