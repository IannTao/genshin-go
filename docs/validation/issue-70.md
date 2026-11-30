# #70 普通启动内置抓包全链路同步与自动停止验收

本记录覆盖 Issue #70 的自动化验收范围：从 NSH 根组件的真实「普通启动」操作出发，经可注入包来源回放录制登录，走真实解密、结构匹配、GUID 合并、GOOD 聚合与按 UID 分类落库，验证四类收齐自动结束、取消/跳过/游戏退出与启动失败路径保留已保存数据。真实 `pktmon`、Windows UAC 与游戏登录不在本票自动化范围内，按父规格 #64 的约定随 #75 在 Windows 国服官服实机记录。

## 自动化覆盖

- **默认来源**：未保存 GGScanner 设置时，普通启动使用内置抓包；已保存外部扫描器设置的既有测试继续走 GGScanner 路线（过渡期兜底，来源选择与标记属 #73）。
- **准备与启动**：准备阶段先拉起包来源并加载密钥与数据表；等待期间可「直接启动游戏」，跳过本次同步但游戏照常启动；游戏启动失败时同步以「游戏启动失败，已结束本次同步」如实结束。
- **完整登录重放**：`src/capture/testdata/recorded_inventory.json` 回放登录握手、两批物品、角色与成就；实际 UID 自动建档并设为活动 UID（仅在尚无活动 UID 时），四类条数与各类更新时间显示在同步结果中，四类收齐后自动停止并关闭本次抓包会话。
- **逐类保存与中断保留**：角色、武器、圣遗物、成就分别写入现有 `owned_characters`、`inventory_snapshots`（按类别覆盖位）、`achievement_records`；取消或游戏退出时先落盘已到达类别，重开应用仍可查。
- **旧会话与 UID 校验**：新登录握手/断线会清空上一会话聚合；Pipeline 仅在已验证 UID 之后保存，登录响应无法校验时返回错误。
- **单任务与防回退**：启动入口的 launching 守卫保证一次启动只跑一个同步任务；落库前按内容签名去重，角色写入沿用会话/修订/来源时间守卫，成就只增不撤，物品批次按类别覆盖，未到达类别保留上一份快照。
- **零 schema 变更**：内置抓包写入既有表，角色资料、背包仓库与成就管理页直接读取同一批记录。

## 验证命令

```powershell
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --lib
./scripts/check-windows.ps1
```

## 验证状态

- **Rust 单元测试**：`cargo test --locked --lib` 为 `155 passed; 0 failed; 7 ignored`，含 `capture::sync` 的四类落库、重复保存去重、部分物品批次保留旧圣遗物、成就部分同步保留既有标记与完成时间。
- **NSH 隔离夹具**：`capture.test.ts` 覆盖完整登录自动停止与结果、取消后重开可查、游戏退出保留已保存类别、准备阶段直接启动、启动失败如实结束与重复点击只启动一次。
- **全量门禁（已通过，2026-11-30）**：`./scripts/check-windows.ps1` 完成格式/Clippy、`cargo test --locked --lib`（`155 passed; 0 failed; 7 ignored`）、NSH 根组件（`183 passed, 0 failed, 7 skipped`）与隔离夹具（`64 passed, 0 failed`）。
- **Windows 实机 `pktmon`、UAC 与游戏登录**：未在本票执行，保留给父规格 #75 的实机验证记录。
