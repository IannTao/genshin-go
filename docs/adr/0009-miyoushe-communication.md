# 下沉米游社通信模块并统一传输与风控分类

此前米游社远端调用分成三套独立实现：`account_service` 的 Passport SDK 与裸 azure 请求、`community_service` 的 reqwest 签到、`inventory/mihoyo` 的 reqwest 养成计算器。三套各自构建客户端、附加敏感 Cookie、判断 HTTP 状态、按大小读取分块响应、解析 `retcode`，并以略有差异的方式识别授权失效与「验证码 / 人机验证」风控。UID 查询与社区签到还各自手写一份 md5 DS2 签名。

现新增 `src/miyoushe.rs` 作为唯一通信深模块：

- **传输**：统一构建禁用重定向与重试的 reqwest 客户端，按调用方超时发送请求，以敏感头附加 Cookie，并在限额内读取分块 JSON。
- **状态与风控**：HTTP 401 → 授权失效；`retcode -100` → 授权失效；`retcode 1034` 或 `message` 包含「验证码 / 人机验证」→ 安全验证；其余非零 → 业务拒绝；缺少 `retcode` → 格式错误。
- **签名**：改用 `uigf_mihoyo::ds` 的 V2 实现，UID 查询与社区签到的盐常量集中到共享模块，删除两处手写 md5 拼接。
- **Passport SDK 适配**：扫码、轮询与授权检查继续使用 `uigf-mihoyo` 强类型端点；SDK 响应的网络、大小与 JSON 解析统一经共享适配。裸 azure 的 UID 查询改走共享 reqwest 传输。
- **错误模型**：共享层返回分类枚举（超时、网络、HTTP 状态、Cookie、过大、格式、缺少状态码、授权、验证、签名），由各协议模块翻译为原有精确中文文案；共享层不拼接用户文案。
- **状态区分**：HTTP 408/504 保留为独立状态而非直接折叠为超时，使签到与养成计算器继续分别显示原有的「请求失败 / 响应超时」文案。

Passport 扫码状态（如 `-3501` 过期、`-3505` 取消）仍留在 `account_service` 的协议层，因为它们是扫码会话状态而非通用风控分类。`NativeMiyousheAdapter` 接缝与 `MiyoushePort` 接口保持不变，用户可见行为、重试策略与文案不变。

> 2026-12-05 后续修订（[#103](https://github.com/IannTao/genshin-go/issues/103)）：背包与养成材料统一改由内置抓包提供，`inventory/mihoyo` 养成计算器同步与 `MiyoushePort::sync_mihoyo_materials` 已移除。本文保留当时下沉通信层的背景，`src/miyoushe.rs` 继续服务扫码、授权检查与签到。

> 2026-12-14 后续修订（[#195](https://github.com/IannTao/genshin-go/issues/195)）：`src/miyoushe.rs` 升级为 `core/src/miyoushe/` 深模块目录，社区签到、游戏签到与养成材料同步协议（`#103` 后仍保留的 calculator 实现）连同纯请求/结果结构整体迁入 `core::miyoushe`；工作台只在原有模块路径上公开重导出，既有夹具与 UI 装配不变。
>
> - **传输 seam**：新增 `Transport::send(Request)` 内部接缝，一次请求携带方法、URL、协议头、可选敏感 Cookie、可选 JSON 正文、单次超时与响应上限。生产适配器是共享的 `Client`（进程级 `OnceLock`，禁用重定向与重试）；测试适配器 `MemoryTransport` 按脚本回放内存响应并记录请求顺序，无需触网即可覆盖多步协议编排。
> - **统一风控**：`classify` 现在先识别 `data/根级` 的 `risk_code`、`is_risk`、`captcha`，命中即返回 `Verification`；原先只存在于游戏签到的 `has_risk_marker` 下沉为共享 `has_risk_marker`，各协议不再各自判断。
> - **合并重复判定**：两个签到协议共用 `sign_in::submission` 的「成功 / 已签到 / 拒绝」判定（游戏签到的 `-5003` 作为可选已签到码传入）、共用「已签到」文案短语识别与 `Failure` 映射；玩家文案仍由各协议 module 通过 `ReplyText` 与本地 `rejected` 文本翻译，`account_service` 与材料同步保留各自文案。
> - **直接 async**：扫码创建/轮询、UID 归属校验与授权检查改为 `async fn`，运行在应用运行时上；删除每次调用新建的 current-thread Tokio runtime 与 `spawn_blocking` 桥接。Passport SDK 端点另设私有 `Passport` 接缝（生产 `SdkPassport`，测试脚本适配器），使扫码轮询与换票在同一假传输下完成多步编排验证。
>
> > 2027-01-01 后续修订（[#355](https://github.com/IannTao/genshin-go/issues/355)）：社区签到三个请求改经共享 `RecordClient::fetch_community` 发送，复用 `game_record` 的共享指纹头/DS2/实例级 `device_fp` 缓存（社区提交仅追加应用端 `content-type` 与 `x-rpc-verify_key`），并删除旧 `okhttp/4.9.3`、`2.106.2`、独立请求头与 `HOST`。签到失败分类新增脱敏 `FailureDetail`（`retcode`/`message`/北京时间）与 `-464` 授权码、`1008` 重复打卡已签到码；详见 [miyoushe-record-client.md](../../docs/architecture/miyoushe-record-client.md)。

