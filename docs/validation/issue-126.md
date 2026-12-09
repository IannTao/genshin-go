# #126 协议层换装验证记录

验证日期：2026-12-06。验证对象：国服官服原神 `7.2.0`（`YuanShen.exe`，PE `TimeDateStamp=0x6AD886FB`）。

> 本轮只做协议调研与离线分析，**未向真实账号发送任何换装请求，未修改游戏内存**。下方「真机」步骤均为待执行清单，不代表已通过。

## 协议与字段

7.2 高置信度外部证据（AstaPS 7.2.0 生成协议；国服客户端需用抓包复核）：

| 消息 | 方向 | 字段 | CmdId |
|---|---|---|---:|
| `WearEquipReq` | C2S | `avatar_guid=8`（uint64）、`equip_guid=4`（uint64） | 126 |
| `WearEquipRsp` | S2C | `equip_guid=5`（uint64）、`retcode=6`（int32）、`avatar_guid=9`（uint64） | 2481 |
| `AvatarEquipChangeNotify` | S2C | `weapon=15`、`reliquary=8`、`equip_guid=11`、`avatar_guid=10`、`item_id=9`、`equip_type=12` | 5724 |

关键结论：

- 请求没有部位字段；部位由服务端按 `equip_guid` 对应实例推导。
- 请求没有锁定/来源标记；锁定由 `SetEquipLockStateReq` 单独维护。
- 请求没有消息体序号；序号在 `PacketHead.client_sequence_id` 与 KCP 序列号中。
- `WearEquipRsp.retcode = 0` 表示接受；逐件结果需按 GUID 关联 `AvatarEquipChangeNotify` 或穿戴后重读快照。
- 字段号与 CmdId 会随版本漂移：6.x 公开 dump 为 `avatar_guid=9`、`equip_guid=2`、CmdId 25796/29365。不得硬编码 6.x/7.1 的值。

## 离线确认步骤（本轮未执行，不需要发包）

1. 老板正常启动游戏并开启内置抓包，手动在游戏内给一个角色换一件圣遗物。只做人工操作。
2. 用 `%TEMP%` 下的 pcapng，经 `GameSniffer` + `DispatchKeys` 解密，导出该时段所有 CmdId 与 `PacketHead`。
3. 换装前后各读一次角色/背包快照，找到装备归属发生变化的那条 C2S 命令：
   - 记录实际 CmdId；
   - 解析 body 的字段号与 wire type；
   - 确认两个 varint 字段分别等于目标角色 GUID 与圣遗物 GUID。
4. 在同一次操作中确认 `WearEquipRsp`（retcode）与 `AvatarEquipChangeNotify`（avatar/equip/item/equip_type）。
5. 若与上表不一致，以国服 7.2 抓包为准并更新本文；不要按第三方值实现。

## 真机发送门槛（本轮未执行）

| # | 前置/步骤 | 预期 | 状态 |
|---|---|---|---|
| 1 | 老板指定测试账号与窗口，记录角色五部位当前装备、GUID、指纹到临时备份 | 可回滚 | 未执行 |
| 2 | 只对当前角色、只换一个花部位、只发一次 `WearEquipReq` | retcode 0，游戏内装备变化 | 未执行 |
| 3 | 穿戴后重读快照并重新登录 | 装备仍在新角色/新部位 | 未执行 |
| 4 | 对另一名角色执行同一实例的转移 | 实例从原角色转移到目标角色 | 未执行 |
| 5 | 空位预设 | 不发送请求，目标部位原装备不变 | 未执行 |
| 6 | 缺失实例 / 指纹不符 | 该部位跳过并报告，其他部位继续 | 未执行 |
| 7 | 失败/异常 retcode/断线/反作弊提示 | 立即停止，不重试，按备份回滚 | 未执行 |
| 8 | 场景/队伍事件触发自动换装 | 通过协议生效，结果与逐件报告一致 | 未执行 |

## 结论

- 协议层路线在当前仓库与当前安全边界内**不能直接实现**：缺少 7.2 国服 CmdId/字段确认、缺少进程内网络发送入口、且 #76/ADR-0013 明确不采用该路线。
- 本轮不勾选 #126 的真机验收项；#126 保持 open，等待老板决定是否修订 ADR、是否投入发送入口逆向、是否提供测试账号与回滚窗口。
- 完整调研、方案与工作量见 `docs/research/issue-126-protocol-equip-feasibility.md`。
