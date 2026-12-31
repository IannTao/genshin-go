# MiYouShe 共享 RecordClient 与社区签到约定

本文说明 `crates/core/src/miyoushe/record_client.rs` 作为所有国服 `game_record` 端点（实时便签 `dailyNote`、战绩总览 `index`）与社区签到端点唯一请求客户端的约定。修改米游社协议前先读本文；任务 spec 若要求升级米游社客户端版本、请求头、设备指纹或风控码，必须一次覆盖全部使用端并更新共享契约测试。

## 端点与导航

| 端点 | 模块 | 路径 | 失败类型 |
| --- | --- | --- | --- |
| 实时便签 | `crates/core/src/miyoushe/daily_note.rs` | `/game_record/app/genshin/api/dailyNote` | `DailyNoteFailure` |
| 战绩总览 | `crates/core/src/miyoushe/game_record.rs` | `/game_record/app/genshin/api/index` | `GameRecordFailure` |
| 社区签到任务状态 | `crates/core/src/miyoushe/community_sign_in.rs` | `/apihub/wapi/getUserMissionsState?point_sn=myb` | `sign_in::Failure` |
| 社区签到提交 | `crates/core/src/miyoushe/community_sign_in.rs` | `/apihub/app/api/signIn` | `sign_in::Failure` |
| 社区签到公开奖励 | `crates/core/src/miyoushe/community_sign_in.rs` | `/apihub/wapi/getMissions?point_sn=myb` | `sign_in::Failure` |
| 共享客户端 | `crates/core/src/miyoushe/record_client.rs` | — | `RecordFailure` |
| 工作台社区签到会话 | `crates/workbench/src/community_sign_in.rs` | — | `Failure`（含 `FailureDetail`） |
| 工作台会话 | `crates/workbench/src/daily_note.rs` | — | `HomeDailyNoteSnapshot` |
| 工作台授权装载 | `crates/workbench/src/account_grant.rs` | — | `GrantLoadError` |

端点模块只保留端点路径/盐/查询、响应解析和玩家可读文案；请求 URL、查询参数 `role_id`/`server=cn_gf01`、DS2 签名、指纹头和传输错误分类统一由 `RecordClient` 生成。社区签到通过 `RecordClient::fetch_community(CommunityRequest)` 复用同一指纹头、同一实例级 `device_fp` 缓存与 DS2；`app_json=true` 时只额外附带 `content-type: application/json; charset=UTF-8` 与 `x-rpc-verify_key`（`APP_ID`）。业务 `retcode` 在 `miyoushe::sign_in` 分类并保留脱敏诊断。

## 共享请求指纹与版本

`RecordClient::fetch(transport, RecordRequest)` 固定发送以下共享头（`dailyNote` 与 `index` 完全一致）；`fetch_community` 发送同一组共享头（社区提交 POST 另加上述两个应用端头，状态/奖励 GET 仅共享头）：

- 客户端身份：`x-rpc-client_type: 5`、`x-rpc-app_version: 2.102.1`、`x-rpc-tool_verison: v5.0.1-ys`、`user-agent` 尾缀 `miHoYoBBS/2.102.1`。
- 设备画像：`x-rpc-device_id`、`x-rpc-device_model: M2101K9C`、`x-rpc-device_name: Xiaomi M2101K9C`、`x-rpc-platform: android`、`x-rpc-sys_version: 13`、`x-rpc-channel: miyousheluodi`、`x-rpc-lang: zh-cn`、`x-requested-with: com.mihoyo.hyperion`。
- 来源：`accept`、`origin: https://webstatic.mihoyo.com`、`referer: https://webstatic.mihoyo.com/`。
- 可选设备指纹：`x-rpc-device_fp`（见下节）。
- 签名：`DS` 为 `BINDING_SALT` 的 DS2 头，签名为空前缀加 `role_id=...&server=cn_gf01` 查询串。
- Cookie 通过 `Request.cookie` 单独传递（生产 `Client` 标记为敏感头），不进入 `headers` 数组。

版本升级只改 `record_client.rs` 中的 `APP_VERSION` 与配套 UA 字符串，并同步检查 `TOOL_VERSION` 与契约测试；禁止在 `daily_note.rs`、`game_record.rs` 或任何新 `game_record` 端点模块重新定义 `APP_VERSION`、`USER_AGENT`、`x-rpc-*` 头数组或 `HOST`。

## device_fp 生命周期与隔离

- `RecordClient` 持有实例级 `Arc<Mutex<HashMap<String, String>>>` 缓存（最多 64 个 device_id，满后清空），不再是进程全局 `OnceLock`。
- 生产端 `NativeMiyousheAdapter` 持有一个 `RecordClient`；每次跨 async 边界只 `clone()` 其句柄，`Arc` 共享同一实例缓存，使同一进程内多次刷新与社区签到共用同一 `device_fp`。
- `RecordClient::new()` 创建独立缓存；测试为每个脚本化 `Transport` 新建客户端，因此不同用例可以安全复用相同 `fake device_id`，缓存不会跨 `Transport` 泄漏。
- 指纹获取走 `POST https://public-data-api.mihoyo.com/device-fp/api/getFp`，不携带 Cookie；`retcode != 0`、`data.code != 200`、空值、超长或非法字符都视为无效。
- 获取失败或响应无效时降级为不带 `x-rpc-device_fp` 继续请求记录端点，并且不写入缓存，下次调用会重试；日志只描述失败类别，不打印 Cookie、`device_fp` 或完整请求头。

## 失败翻译与风控码分类

`RecordFailure::from_transport` 把 `TransportFailure` 统一归类为 `Authorization`、`Verification(code)`、`Timeout`、`Rejected(code)`、`Network`、`Http(status)`、`TooLarge`、`Format`、`Clock`；其中 HTTP 408/504 归为 `Timeout`，`Cookie` 归为 `Authorization`。`classify` 在共享层处理：

- 授权码：`-100`、`10001` → `Authorization`；签到协议层另有 `-464` → `Authorization`（不改变 `account_service` 的换票停用专用文案）。
- 风控码：`1034`、`5003`、`10035`、`10041`，以及 `data`/`data.gt_result` 中的 `risk_code`、`is_risk`、`captcha`、`gt`、`challenge` 标记与「验证码/人机验证/安全验证/完成验证/安全校验/滑块验证/行为验证/风控」消息 → `Verification`。
- 其他非零 `retcode` → `Rejected(code)`。
- 签到「已签到」：`1008`（社区重复打卡）、`-5003`（游戏重复签到）或消息短语「已签到/已经签到/请勿重复签到/重复打卡/请勿重复打卡/已经打卡」→ `Submission::AlreadySigned`，不得误判为失败或风控。

端点模块只做领域映射与文案：

- 实时便签：`Rejected(10102)` 未公开、`10101` 今日次数上限、`-110`/`1028` 请求频繁，其余由 `RecordFailure::translate` 使用 `RecordCopy` 生成「米游社实时便签…」文案。
- 战绩总览：`Rejected(10102)` → `GameRecordFailure::Private`，其余由 `RecordFailure::translate` 使用「米游社战绩…」文案。
- 社区签到：`Verification`/`Authorization` 携带 `FailureDetail { retcode, message, occurred_at }`；其他拒绝写入 `Failure::Other` 的文本也包含脱敏后的服务代码/消息/时间。`miyoushe::sign_in::sanitize_server_message` 统一去除控制字符、遮蔽 `cookie/stoken/ltoken/account_id/device_fp/authorization` 等键值、请求凭据明文与长不透明 token，并截断到 120 字符；`FailureDetail::summary()` 生成「服务代码 5003 · 消息 · 北京时间」诊断行。
- `RecordFailure::translate`、签到失败详情与日志均不得包含 Cookie、`device_fp` 或账号 cookie 值。工作台社区签到卡片在失败时以独立「失败详情」行展示 `FailureDetail::summary()`；`Verification` 引导前往米游社完成安全验证，`Authorization` 引导重新扫码续期并触发续期横幅。
- 社区签到 7 日明细只展示当前会话内存日历已观测到的结果：漏签/未观测历史日期显示「未检查 / 未知」是预期语义（社区签到无补签接口，不以任务定义回填、不显示 0）；失败日显示「失败 / 未领取」，不误判为已签到。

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

- Rust 单测 `record_endpoint_modules_do_not_define_duplicate_headers_or_global_caches` 扫描 `crates/core/src/miyoushe/*.rs`：所有子模块禁止新增 `OnceLock`；`daily_note.rs`、`game_record.rs` 与 `community_sign_in.rs` 禁止出现 `APP_VERSION`、`USER_AGENT`、`x-rpc-app_version`、`x-rpc-tool_verison`、`x-rpc-client_type`、`x-rpc-verify_key`、`miHoYoBBS`、写死的 `2.102.1`/`2.106.2`/`2.71.1`、`okhttp/4.9.3`、`HOST` 等重复定义。
- `all_game_record_endpoints_share_the_same_header_and_version_contract`、`community_sign_in_requests_share_record_client_headers_and_cache_device_fp` 与 `loopback_client_transports_shared_headers_for_both_record_paths` / `loopback_client_transports_shared_headers_for_community_requests` 分别用内存 `MemoryTransport` 与真实 `Client`+本机回环 TCP 验证共享头快照、实例级 `device_fp` 缓存与社区提交 `content-type`/`x-rpc-verify_key` 增量，快照用 `[DS]`/`[device_fp]` 脱敏且断言不含 Cookie 明文。
- `crates/core/src/miyoushe/community_sign_in.rs` 单测覆盖 `5003`/`1034`/`10035`/`10041`/风险标记/验证码消息→`Verification`、`-100`/`10001`/`-464`→`Authorization`、`1008` 与「重复打卡」→已签到、风险标记短路、拒绝详情与 Cookie/`device_fp` 脱敏断言；工作台单测覆盖 7 日历史「未检查/未知」不补齐、授权缺失阻断与失败详情行。
- `scripts/check-architecture.ps1` C8（由 `scripts/check-static.ps1` 零豁免调用）已静态检查 `crates/core/src/miyoushe/*.rs` 的 `OnceLock` 与端点重复版本/header/`HOST`/旧 UA，并把 `community_sign_in.rs` 纳入共享指纹端点；`check-windows.ps1` 的 `cargo test --locked --lib` 继续覆盖 `miyoushe::record_client`、`miyoushe::sign_in`、`community_sign_in` 与 `daily_note::interface_tests`。总索引见 [docs/architecture/README.md](README.md)。
