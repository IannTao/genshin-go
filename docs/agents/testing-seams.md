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
- 新增测试默认新建 `tests/.fixture/tsx-<page>-*.test.tsx`（或 `.windows/tsx-<page>-*.test.tsx`）；不要把新用例追加到根 `App.test.tsx`。若必须改根测试，说明替换/下沉了哪个旧用例，禁止复制一份堆叠。

## 具体决策清单

1. 纯计算/解析/状态转移 → Rust 单测；不要为它打开 `nsh` 应用。
2. 设计令牌、对比度、焦点环、样式真源 → fixture 级无窗口测试（例如 `tests/.fixture/tsx-design-tokens.test.tsx`）；不要用真实窗口跑纯令牌。
3. 图标/缓存/模型/异步竞态 → fixture 级测试用可注入 adapter/loopback 服务；生产 `ImageCache` 预置走 `ImageCache` 内部 `fixture` API，禁止手写 `index.json`。
4. 跨桥接/跨页面业务流程 → 意图级 `WorkbenchDriver`；优先 fixture host 或隔离数据目录，避免固定 `wait(ms)`，改用 `waitFor`/`waitUntil` 条件等待。
5. 真实 Windows 窗口只保留少量关键烟测：高危弹窗键盘合同、窄窗布局不截断、主题/渲染交接；其余下沉 fixture/单测。
6. 截图确定性：JS 端传固定 `clock: { time: CAPTURE_FIXED_TIME }`；native 侧只在 capture/test 路径注入 `GENSHIN_GO_FIXED_SIGN_IN_DAY`（生产不设则用真实北京日期），基线由脚本生成而非手改。

## 防复发检查

- Rust 单测与 `tests/.fixture/lib.rs` 的 `production_isolation_tests` 守卫：`daily_note_fixture_images` cfg、`seed_ui_fixture` 的 `required-features`、production bridge 无 `fixture::record_*`、fixture/example 不手写 `index.json`。
- release 配置检查：默认特性 `cargo check --locked -p genshin-go-workbench --lib` / `cargo build --release` 不引用 `daily_note_fixture_images` 或 `fixture::`；`cargo tree -e features` 不启用 `fixture`。
- 根 `App.test.tsx` 保持小体积冒烟入口；请求评审时检查改动是否把新用例堆回根文件或真实窗口文件。
- `.windows` 尚未纳入默认 `nsh test` 阶段；接入统一门禁（含 fixture 接线）由 #346 负责，当前本地按受影响文件手工加跑 `nsh test <file> --target windows`。
