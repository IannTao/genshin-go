# MiYouShe game_record 共享 RecordClient 约定

本文说明 `crates/core/src/miyoushe/record_client.rs` 作为所有国服 `game_record` 端点（实时便签 `dailyNote`、战绩总览 `index` 及后续端点）唯一请求客户端的约定。修改米游社协议前先读本文；任务 spec 若要求升级米游社客户端版本、请求头、设备指纹或风控码，必须一次覆盖全部使用端并更新共享契约测试。

## 端点与导航

| 端点 | 模块 | 路径 | 失败类型 |
| --- | --- | --- | --- |
| 实时便签 | `crates/core/src/miyoushe/daily_note.rs` | `/game_record/app/genshin/api/dailyNote` | `DailyNoteFailure` |
| 战绩总览 | `crates/core/src/miyoushe/game_record.rs` | `/game_record/app/genshin/api/index` | `GameRecordFailure` |
| 共享客户端 | `crates/core/src/miyoushe/record_client.rs` | — | `RecordFailure` |
| 工作台会话 | `crates/workbench/src/daily_note.rs` | — | `HomeDailyNoteSnapshot` |
| 工作台授权装载 | `crates/workbench/src/account_grant.rs` | — | `GrantLoadError` |

端点模块只保留端点路径、响应解析和玩家可读文案；请求 URL、查询参数 `role_id`/`server=cn_gf01`、DS2 签名、指纹头和错误分类统一由 `RecordClient` 生成。

## 共享请求指纹与版本

`RecordClient::fetch(transport, RecordRequest)` 固定发送以下共享头（`dailyNote` 与 `index` 完全一致）：

- 客户端身份：`x-rpc-client_type: 5`、`x-rpc-app_version: 2.102.1`、`x-rpc-tool_verison: v5.0.1-ys`、`user-agent` 尾缀 `miHoYoBBS/2.102.1`。
- 设备画像：`x-rpc-device_id`、`x-rpc-device_model: M2101K9C`、`x-rpc-device_name: Xiaomi M2101K9C`、`x-rpc-platform: android`、`x-rpc-sys_version: 13`、`x-rpc-channel: miyousheluodi`、`x-rpc-lang: zh-cn`、`x-requested-with: com.mihoyo.hyperion`。
- 来源：`accept`、`origin: https://webstatic.mihoyo.com`、`referer: https://webstatic.mihoyo.com/`。
- 可选设备指纹：`x-rpc-device_fp`（见下节）。
- 签名：`DS` 为 `BINDING_SALT` 的 DS2 头，签名为空前缀加 `role_id=...&server=cn_gf01` 查询串。
- Cookie 通过 `Request.cookie` 单独传递（生产 `Client` 标记为敏感头），不进入 `headers` 数组。

版本升级只改 `record_client.rs` 中的 `APP_VERSION` 与配套 UA 字符串，并同步检查 `TOOL_VERSION` 与契约测试；禁止在 `daily_note.rs`、`game_record.rs` 或任何新 `game_record` 端点模块重新定义 `APP_VERSION`、`USER_AGENT`、`x-rpc-*` 头数组或 `HOST`。

## device_fp 生命周期与隔离

- `RecordClient` 持有实例级 `Arc<Mutex<HashMap<String, String>>>` 缓存（最多 64 个 device_id，满后清空），不再是进程全局 `OnceLock`。
- 生产端 `NativeMiyousheAdapter` 持有一个 `RecordClient`；每次跨 async 边界只 `clone()` 其句柄，`Arc` 共享同一实例缓存，使同一进程内多次刷新复用指纹。
- `RecordClient::new()` 创建独立缓存；测试为每个脚本化 `Transport` 新建客户端，因此不同用例可以安全复用相同 `fake device_id`，缓存不会跨 `Transport` 泄漏。
- 指纹获取走 `POST https://public-data-api.mihoyo.com/device-fp/api/getFp`，不携带 Cookie；`retcode != 0`、`data.code != 200`、空值、超长或非法字符都视为无效。
- 获取失败或响应无效时降级为不带 `x-rpc-device_fp` 继续请求记录端点，并且不写入缓存，下次调用会重试；日志只描述失败类别，不打印 Cookie、`device_fp` 或完整请求头。

## 失败翻译与风控码分类

`RecordFailure::from_transport` 把 `TransportFailure` 统一归类为 `Authorization`、`Verification(code)`、`Timeout`、`Rejected(code)`、`Network`、`Http(status)`、`TooLarge`、`Format`、`Clock`；其中 HTTP 408/504 归为 `Timeout`，`Cookie` 归为 `Authorization`。`classify` 在共享层处理：

- 授权码：`-100`、`10001` → `Authorization`。
- 风控码：`1034`、`5003`、`10035`、`10041`，以及 `data`/`data.gt_result` 中的 `risk_code`、`is_risk`、`captcha`、`gt`、`challenge` 标记与「验证码/人机验证/安全验证/风控」消息 → `Verification`。
- 其他非零 `retcode` → `Rejected(code)`。

端点模块只做领域映射与文案：

- 实时便签：`Rejected(10102)` 未公开、`10101` 今日次数上限、`-110`/`1028` 请求频繁，其余由 `RecordFailure::translate` 使用 `RecordCopy` 生成「米游社实时便签…」文案。
- 战绩总览：`Rejected(10102)` → `GameRecordFailure::Private`，其余由 `RecordFailure::translate` 使用「米游社战绩…」文案。
- `RecordFailure::translate` 与日志均不得包含 Cookie、`device_fp` 或账号 cookie 值。

## 工作台 DailyNoteSession

- `crates/workbench/src/account_grant.rs` 的 `load_verified_web_grant` 统一从 `LocalDb` 装载 `CommunityGrant`，实时便签与战绩总览共用，缺失授权映射为端点各自的 `Authorization`。
- `DailyNoteSession` 通过 `MiyoushePort` 注入异步结果，由 `generation` 代际守卫丢弃过期响应；刷新成功后写回 `daily_note_cache`，失败时保留带 `fetched_at` 的旧缓存并以 `degraded`/`stale` 展示。
- `crates/workbench/src/daily_note.rs` 的 `interface_tests` 模块使用隔离 `TempDb` 与脚本化 `MiyoushePort` 覆盖：缓存落盘/启动读取、失败保留带时间戳缓存、乱序响应丢弃、授权/风控/超时/未公开错误映射与缺失授权不发起远端调用。这些测试在 `cargo test --lib` 与 `check-windows.ps1` 的 Rust 单测阶段自动运行。

## 新增 game_record 端点清单

1. 新模块只接受 `&RecordClient` 与 `&dyn Transport`，调用 `client.fetch(transport, RecordRequest { path, uid, cookie, device_id })`。
2. 定义本端点的 `RecordCopy` 并把 `RecordFailure` 映射到本端点公开错误枚举，不复制 `TransportFailure` 匹配。
3. 在 `record_client.rs` 的 `all_game_record_endpoints_share_the_same_header_and_version_contract` 矩阵补充端点路径与最小成功响应，验证共享头、版本、UA、DS2 与脱敏快照。
4. 不新增进程级 `OnceLock` 或静态 `HashMap` 缓存；需要跨调用缓存时复用注入的 `RecordClient` 实例。
5. 更新本文端点表与 `docs/adr/0009-miyoushe-communication.md` 的相关修订指针（如涉及通信层约定）。

## 防复发护栏

- Rust 单测 `record_endpoint_modules_do_not_define_duplicate_headers_or_global_caches` 扫描 `crates/core/src/miyoushe/*.rs`：所有子模块禁止新增 `OnceLock`；`game_record` 端点模块禁止出现 `APP_VERSION`、`USER_AGENT`、`x-rpc-app_version`、`x-rpc-tool_verison`、`x-rpc-client_type`、`miHoYoBBS`、旧版 `2.71.1`、`HOST` 等重复定义。
- `all_game_record_endpoints_share_the_same_header_and_version_contract` 与 `loopback_client_transports_shared_headers_for_both_record_paths` 分别用内存 `MemoryTransport` 与真实 `Client`+本机回环 TCP 验证双端点共享头快照，快照用 `[DS]`/`[device_fp]` 脱敏且断言不含 Cookie 明文。
- `scripts/check-architecture.ps1` C8（由 `scripts/check-static.ps1` 零豁免调用）已静态检查 `crates/core/src/miyoushe/*.rs` 的 `OnceLock` 与端点重复版本/header/`HOST`；`check-windows.ps1` 的 `cargo test --locked --lib` 继续覆盖 `miyoushe::record_client` 与 `daily_note::interface_tests`。总索引见 [docs/architecture/README.md](README.md)。
