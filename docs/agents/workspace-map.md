# 工作区与文档索引

按需查阅，避免探索期全量读取同名历史原型或交互清单。

## 文档可信边界

- **权威规格与评审稿**：
  - [docs/specs/launcher-workbench.md](../specs/launcher-workbench.md)：原九入口桌面工作台、用户故事与验收行为基线；[ADR-0014](../adr/0014-genshin-db-encyclopedia-and-data-pack.md) 与 GitHub Spec `#95` 已确立演进为十入口（新增游戏资料库，并收口系统设置备份恢复、手填库存、GOOD 背包导入与米游社材料同步）。
  - [docs/genshin-go.fig](../genshin-go.fig)：桌面工作台各页面与交互状态权威设计稿（通过 `figcraft` MCP 查看与编辑，操作约定见 [figcraft-recipes.md](figcraft-recipes.md)）。
  - [docs/specs/single-account-authorization.md](../specs/single-account-authorization.md)：专项行为规格。
  - [docs/game-data.md](../game-data.md)：内置抓包映射表的生成、发布、缓存与回退约定。
  - [docs/genshin-db.md](../genshin-db.md)：自托管简体中文**游戏资料包**的投影、校验、发布与 `genshin-db` 分发约定。
- **阶段快照与验证记录**（以当前源码及 `docs/specs/` 为准）：
  - [docs/launcher-workbench.md](../launcher-workbench.md)：功能清单与工作区接入状态快照。
  - `docs/validation/`：实机与交互验证脚本和记录。
  - `docs/specs/launcher-tickets/`：一期 T01–T28 票稿与发布/同步脚本。
- **历史规格（非实现基准）**：`docs/launcher-scope.md`、`docs/specs/launcher-phase-one.md`、[docs/specs/ggscanner-launch-sync.md](../specs/ggscanner-launch-sync.md)。

## 源码与测试入口

- **工作台壳层**：[src/launcher.rs](../../src/launcher.rs) 与 `src/launcher/{home,launch,sidebar,topbar,settings,tests}.rs`（含启动编排 `GameLauncher` 与无头布局验证工具 `LayoutHarness`）。
- **业务模块**：`src/` 下的 `game_install`（官方安装任务、`sophon` 传输接缝与暂停/校验流水线）、`accounts`、`community_sign_in`、`profile`、`roster`、`wishes`、`inventory`、`achievements`、`growth`、`plugins`（`config.rs` 统一 `config.ini` 引擎与升级合并、`state.rs` 持久化注入开关、`store.rs` 管理插件目录与压缩包）、`capture`（内置抓包的包来源接缝与录制夹具回放、pktmon 提权 helper 原始包回传、登录解密与密钥加载；`pipeline/` 字段号无关匹配、GUID 聚合与 GOOD v3 导出；`sync.rs` 普通启动编排、按 UID 逐类落库与四类收齐自动结束；`game_data.rs` 自托管映射表的下载、TTL 缓存、完整性校验与缺失映射告警；KCP、XOR 解密与 protobuf 定义来自 `vendor/auto-artifactarium`）。
- **游戏资料包运行时**：`src/encyclopedia.rs`（覆盖路径 / 缓存 / 内置基线加载、校验和与 12 类阈值校验、24 小时 TTL 后台原子更新、自然中文检索、GOOD 键与内部 ID 静默反查、角色/武器成长与精炼试算、敌人抗性与材料适用角色/武器反查）与 `src/encyclopedia/ui.rs`（9 分类浏览、组合筛选、分页与跨类中文检索）、`src/encyclopedia/ui/detail.rs`（角色/武器实时试算、材料与跨类详情、带来源记忆的多级返回栈）；`src/image_cache.rs`（白名单 HTTPS 按需图片加载、`<应用数据目录>` 独立磁盘缓存、持久化容量上限与 LRU 淘汰、一键清理、SVG 静默回退；已接入游戏资料库列表与搜索结果）；`src/launcher/settings.rs`（外观 / 资料库 / 关于三页签、资料版本与手动更新、图片缓存上限与清理）。资料包与图片缓存由壳层各打开一次，资料库页与系统设置共用同一实例。
- **基础设施**：`local_db.rs`（本机 SQLite 库、迁移、凭据保护与归档写盘）、`role_data.rs`（按域角色数据通知，供抓包分类同步与删除历史共用变化集合）、`game_proxy.rs`（与桌面、米游社同层的游戏内代理端口、五状态模型与注入/内置开关门控；`game_proxy/protocol.rs` 重导出 `proxy-protocol/` 的私有长度前缀帧、请求/响应/事件编解码与握手允许列表，`game_proxy/pipe.rs` 当前用户 ACL 本机命名管道客户端与握手状态映射，`game_proxy/agent.rs` 只从启动器安装目录解析内置代理）、`agent/`（第一方 `cdylib` 代理：当前用户 ACL 命名管道服务端、夹具/实机快照源、UID/场景/队伍事件与只读穿戴拒绝）、`proxy-protocol/`（启动器与代理共享的线格式和握手策略）、`miyoushe.rs`（米游社 HTTP 传输、DS2 签名与 retcode/风控分类）、`native_environment.rs`（含 `elevation.rs` 提权握手）、`archive_json.rs`、`keyboard.rs`。
- **端到端交互测试**：[App.test.tsx](../../App.test.tsx) 与 `tests/.fixture/`（隔离夹具、`capture.test.ts`、`plugins-launch.test.ts` 与 `.windows/`）。隔离数据目录、离线外部来源、路径输入与异步等待的接缝见 [nsh-test-seams.md](nsh-test-seams.md)。

## NSH UI 约定（Clippy 会拦截，先写对更省时）

- `Signal<T>` 与 `Owner` 实现 `Copy`，不要 `.clone()`。
- UI 装配函数按值接收控制器参数时，需在函数尾部移动该参数，或改为接收 `&` 引用，否则 `needless_pass_by_value` 报错。
- 测试断言错误用 `let Err(error) = expr else { panic!(...) };`（`expect_used` / `expect_err` 被 deny）。
- 测试函数超过 100 行会被 `too_many_lines` 拦截，按场景拆分。
- 数据页与弹窗的布局断言沿用 `LayoutHarness`：新增 `test_id` 同步加入对应 `on_ids` 清单。
