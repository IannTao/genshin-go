# 工作区与文档索引

按需查阅，避免探索期全量读取同名历史原型或交互清单。

## 文档可信边界

- **权威规格与评审稿**：
  - [docs/specs/launcher-workbench.md](../specs/launcher-workbench.md)：九入口桌面工作台、用户故事与验收行为。
  - [docs/launcher-workbench-review.html](../launcher-workbench-review.html)：最新可点击桌面评审稿（27 张画板）。
  - [docs/specs/ggscanner-launch-sync.md](../specs/ggscanner-launch-sync.md) 与 [docs/specs/single-account-authorization.md](../specs/single-account-authorization.md)：专项行为规格。
- **阶段快照与验证记录**（以当前源码及 `docs/specs/` 为准）：
  - [docs/launcher-workbench.md](../launcher-workbench.md)：功能清单与工作区接入状态快照。
  - `docs/validation/`：实机与交互验证脚本和记录。
  - `docs/specs/launcher-tickets/`：一期 T01–T28 票稿与发布/同步脚本。
- **历史原型（非实现基准）**：`src/launcher-prototype.*`、`src/ui-prototype.html`、`docs/launcher-scope.md`、`docs/specs/launcher-phase-one.md`。

## 源码与测试入口

- **工作台壳层**：[src/launcher.rs](../../src/launcher.rs) 与 `src/launcher/{home,sidebar,topbar,settings,tests}.rs`（含无头布局验证工具 `LayoutHarness`）。
- **业务模块**：`src/` 下的 `game_install`、`accounts`、`community_sign_in`、`profile`、`wishes`、`inventory`、`achievements`、`growth`、`backup`、`plugins`、`scanner`。
- **基础设施**：`account_store.rs`、`native_environment.rs`、`archive_json.rs`、`keyboard.rs`。
- **端到端交互测试**：[App.test.tsx](../../App.test.tsx) 与 `tests/.fixture/`（隔离夹具、`scanner.test.ts` 与 `.windows/`）。
