# 测试分层矩阵（Testing Seams）

适用：Genshin-Go TSX UI + Rust 原生扩展。写作与评审前先读 [ADR-0005](../adr/ADR-0005-production-test-isolation.md) 和 [docs/architecture/](../architecture/)。

## 何时用哪一层

| 层 | 位置 / 命令 | 放什么 | 不放什么 | 典型速度 |
| --- | --- | --- | --- | --- |
| Rust 域单测 | `crates/**/src/**` 内 `#[cfg(test)]` / `cargo test --locked --lib <filter>` | 纯算法、解析、状态机、SQLite 迁移、协议映射、调度边界、bridge 投影 | UI 排版、像素坐标、TSX 文案 | 毫秒级 |
| Fixture 级（无窗口） | `tests/.fixture/tsx-*.test.tsx` + `nsh test <file>`（隔离 `GENSHIN_GO_DATA_DIR`/`APPDATA`） | 设计令牌/对比度/焦点环、Controller/QueryState/Driver 契约、图标加载与缓存、组件可访问语义与交互契约 | 重复的 Rust 算法断言、真实窗口键盘物理事件、像素截图 | 秒级 |
| 意图级集成（根/夹具） | `WorkbenchDriver`（`tests/.fixture/workbench-driver.ts`）驱动根 `*.test.tsx` 或 `tests/.fixture` | 按用户意图完成导航、账号/UID、下载/校验、祈愿同步、成就导入等可观察结果；断言可访问名称、角色与业务文案 | 绑死易碎 testID、像素 `layout()` 坐标、每个视口重复同一流程 | 十秒级 |
| 真实 Windows 窗口 | `.windows/*.test.tsx` / `tests/.fixture/.windows/*.test.tsx`（`nsh test --target windows`） | 仅保留关键烟测：真实键盘 `Enter`/`Tab`/`Esc` 默认可取消、焦点归还、窄窗可操作性、截图/主题切换 | 纯函数、令牌/模型单测、每个小布局的重复断言、伪造真实出图失败 | 分钟级 |
| 黄金截图 | `scripts/capture-ui.ps1 -Seeded` + `scripts/check-ui-golden.ps1 -Exact` | 9 页默认态 + 关键状态矩阵的浅/深 `1920×1280` 真实渲染回归 | 用截图代替行为断言、手改基线 PNG | 分钟级 |

## 意图级 `WorkbenchDriver`

- 入口：`WorkbenchDriver.open(entry, options)`；保留 `app` 只读访问供必要的可访问性断言。
- 方法按业务意图命名（`createUidSpace`、`switchUidSpace`、`deleteUidHistory`、`waitReceipt`、`startUigfImport`、`importAchievementFixture`、`reopenLauncher`），不要按“点击 testID X”。
- 优先 `pressAccessible(role, name)` / 可访问名称 / 角色选择器；只有测试契约本身验证 testID/几何时才使用 `id:`、`layout()` 或 `spanStyle()`。
- 新增测试默认新建 `tests/.fixture/tsx-<page>-*.test.tsx`（或 `.windows/tsx-<page>-*.test.tsx`）；不要把新用例追加到根 `App.test.tsx`。根测试已拆分 `Settings.test.tsx` / `Encyclopedia.test.tsx` / `Profile.test.tsx` / `Achievements.test.tsx` / `Plugins.test.tsx` / `Wishes.test.tsx`（`App.test.tsx` 只留壳层冒烟）；若必须改根测试，说明替换/下沉了哪个旧用例，禁止复制一份堆叠。

## 具体决策清单

1. 纯计算/解析/状态转移 → Rust 单测；不要为它打开 `nsh` 应用。
2. 设计令牌、对比度、焦点环、样式真源 → fixture 级无窗口测试（例如 `tests/.fixture/tsx-design-tokens.test.tsx`）；不要用真实窗口跑纯令牌。
3. 图标/缓存/模型/异步竞态 → fixture 级测试用可注入 adapter/loopback 服务；生产 `ImageCache` 预置走 `ImageCache` 内部 `fixture` API，禁止手写 `index.json`。
4. 跨桥接/跨页面业务流程 → 意图级 `WorkbenchDriver`；优先 fixture host 或隔离数据目录，避免固定 `wait(ms)`，改用 `waitFor`/`waitUntil` 条件等待。
5. 真实 Windows 窗口只保留少量关键烟测：高危弹窗键盘合同、窄窗布局不截断、主题/渲染交接；其余下沉 fixture/单测。
6. 截图确定性：JS 端传固定 `clock: { time: CAPTURE_FIXED_TIME }`；native 侧只在 capture/test 路径注入 `GENSHIN_GO_FIXED_SIGN_IN_DAY`（固定北京日期）、`GENSHIN_GO_FIXED_CLOCK`（Unix 秒）与 `GENSHIN_GO_FIXED_UTC_OFFSET`（秒偏移），生产不设则用真实日期/系统时钟/本地时区；seeded `playtime` 与运行期采样共用同一固定时钟，基线由脚本生成而非手改。

## 防复发检查

- Rust 单测与 `tests/.fixture/lib.rs` 的 `production_isolation_tests` 守卫：`daily_note_fixture_images` cfg、`seed_ui_fixture` 的 `required-features`、production bridge 无 `fixture::record_*`、fixture/example 不手写 `index.json`。
- 静态架构护栏：`scripts/check-architecture.ps1`（由 `check-static.ps1` 调用）的 C7 规则检查 `daily_note_fixture_images`/`bridge_observers`/`profile_fixture_seed` 的 cfg、生产代码不得出现 `crate::fixture::` 或夹具 Base64、默认/桌面 feature 不得启用 `fixture`、夹具 manifest 必须显式启用 `fixture`；失败信息指向 [ADR-0005](../adr/ADR-0005-production-test-isolation.md) 与本文件。
- release 配置检查：默认特性 `cargo check --locked -p genshin-go-workbench --lib` / `cargo build --release` 不引用 `daily_note_fixture_images` 或 `fixture::`；`cargo tree -e features` 不启用 `fixture`。
- 根 `App.test.tsx` 保持小体积冒烟入口；请求评审时检查改动是否把新用例堆回根文件或真实窗口文件。
- 本地 `nsh` CLI 必须与 workspace `nsh-*` 依赖固定版本（`0.12.0`）一致；`check-static.ps1` 会拒绝其他版本（例如 PATH 中仍为旧版的 `0.11.x`），请安装匹配 CLI 而非升级依赖版本。
- 统一门禁阶段（`scripts/check-windows.ps1`）：
  1. **根 `*.test.tsx`**：逐个文件运行 `nsh test <file> -j 1`，每个文件独立 `GENSHIN_GO_DATA_DIR`；`-Filter` 同样遍历全部根 `*.test.tsx`（带 `--filter`），不再只跑 `App.test.tsx`。
  2. **隔离夹具 `nsh test`**：在 `tests/.fixture` 目录使用独立 `GENSHIN_GO_DATA_DIR`/`APPDATA` 运行。
  3. **隐藏 `.windows` 阶段**：根 `.windows/*.test.tsx` 与 `tests/.fixture/.windows/*.test.tsx` 由独立串行阶段逐个文件运行 `nsh test <file> --target windows -j 1`；每个文件使用独立临时 `GENSHIN_GO_DATA_DIR` 与 `APPDATA`，根与夹具两组串行执行避免真实窗口互抢焦点；根测试需要预置数据的 `playtime-dialog.test.tsx` / `settings-clear-cache.test.tsx` 用 `seed_ui_fixture` 写入各自数据目录，根组设置 `NSH_APP_DIR` 指向仓库根供 `window-close.test.tsx` 使用；`finally` 恢复全部环境变量、清理临时目录与残留 `_capture_ui_*` / `_capture_fixture_*` 临时测试文件。`-OnlyWindowsTests` 可只跑该阶段做定向验证。
  4. **过期用例处理**：#298 改版后旧根 `.windows/account-history-dialog.test.tsx` 仍按「打开 UID 管理」操作，已删除；历史删除/账号移除/UID 空间移除的键盘合同统一由 `tests/.fixture/.windows/tsx-account-dialogs.test.tsx` 覆盖（不丢覆盖）。新增真实窗口测试只放 `tests/.fixture/.windows/tsx-<page>-*.test.tsx`。
