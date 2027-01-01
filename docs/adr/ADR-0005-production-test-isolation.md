# ADR-0005: 生产测试隔离（Production/Test Isolation）

- 状态：已接受，持续生效
- 关联：#194、#343、[0016-local-db-and-adapter-seams.md](0016-local-db-and-adapter-seams.md)
- 适用：`crates/core`、`crates/workbench`、`apps/desktop`、`tests/.fixture`、根 `*.test.tsx` 与 `*.windows/*.test.tsx`

## 背景

#194 起，生产 interface 不得携带环境变量或全局态故障注入开关；端到端故障序列由临时回环 HTTP 夹具或隔离 fixture host 提供。架构评审 C7（#343）发现隔离夹具仍向生产反向渗漏：

- `daily_note_fixture_images` 的 10 张 Base64 PNG 曾无条件编入发布包；
- fixture host 与 `seed_ui_fixture` 示例曾手写 `ImageCache` 私有 `index.json`；
- 生产桥接曾直接调用 `fixture::record_*` 观测回调；
- 根 `App.test.tsx` 曾把纯设计令牌单测、模型流程与大量交互堆在单文件里，并残留重复的 `AccountApp.tsx`；
- 账号黄金截图受真实北京日期影响，跨日出现基线漂移。

## 决定

1. **生产构建不携带夹具资源与夹具入口**
   - `crates/workbench/src/daily_note_fixture_images.rs` 只在 `#[cfg(any(test, feature = "fixture"))]` 下编译；`feature = "fixture"` 由 `tests/.fixture` 显式启用，发布包不启用。
   - `examples/seed_ui_fixture.rs` 声明 `required-features = ["fixture"]`，只能通过 fixture 特性构建。
2. **缓存预置只走 `ImageCache` 内部 API**
   - fixture 与 seeded screenshot 需要预置图片时调用 `ImageCache::seed_fixture_images` / `preload_for_fixture`（`test`/`fixture` 条件下暴露），不得手写 `objects/` 与 `index.json`。
3. **生产桥接不直接引用 fixture**
   - `achievements/bridge.rs`、`inventory/bridge.rs`、`icon_bridge.rs`、`profile_bridge.rs` 等生产路径不得出现 `crate::fixture::record_*` 或直接依赖 fixture 模块；夹具观测只经 `#[cfg(feature = "fixture")]` 的 `BridgeObservers` 注入（profile 领域不再保留桥接内计数钩子），或留在 fixture host 内。
   - 生产 interface 只接受合法的 URL/本地路径覆盖；禁止重新加入故障注入开关、进程级夹具步进状态或测试专用资源。
4. **日期与时钟确定性只在测试/capture 路径注入**
   - native `sign_in_clock` 生产默认读取真实北京日期；仅 `scripts/capture-ui.ps1` 注入 `GENSHIN_GO_FIXED_SIGN_IN_DAY` 与 JS 固定时钟一致，用于黄金截图确定性。
   - `crates/workbench/src/capture_clock.rs` 读取同一 capture/test 路径的 `GENSHIN_GO_FIXED_CLOCK` / `GENSHIN_GO_FIXED_UTC_OFFSET`；seeded `seed_ui_fixture` 的 playtime/daily-note 时间戳、`playtime` 本地日界与 `NativeDesktopHost::playtime_sample` 共用该固定时钟，使「游戏管理」7 日游玩时长/会话明细在任意系统日期与时区下生成确定性截图；生产未设置环境变量时保持真实系统时钟与本地时区，且固定时钟下采样强制 `running=false` 避免依赖真实游戏进程。
   - fixture host 的 `Environment::sign_in_clock` 与 `playtime_sample` 继续由显式 `sign_in_day`/`playtime_*` signal 驱动，不依赖环境变量。
5. **测试分层与防复发**
   - 纯算法/模型下沉 Rust 单测；设计令牌与 Controller/Driver 契约下沉 fixture 级无窗口测试；端到端交互走意图级 `WorkbenchDriver`；真实 Windows 键盘/焦点烟测放在 `.windows/*.test.tsx`。
   - 生产隔离由 Rust 单测与 `tests/.fixture/lib.rs` 边界 guard 测试、以及 release 配置检查共同守护。
   - 新测试默认放置 `tests/.fixture/tsx-<page>-*.test.tsx` 或 `.windows/`，不得向根 `App.test.tsx` 堆叠新用例；改动根测试文件需说明被替换/下沉的旧用例。

## 后果与护栏

- 发布构建不再包含 Base64 PNG 夹具与 `fixture::record_*` 引用；`cargo check`（默认特性）与 release 配置检查可验证。
- 新增夹具资源时必须同时检查 `Cargo.toml` feature/cfg 与 `tests/.fixture/lib.rs` guard。
- 详细测试分层矩阵见 [docs/agents/testing-seams.md](../agents/testing-seams.md)。
- 静态架构护栏：`scripts/check-architecture.ps1` C7（由 `scripts/check-static.ps1` 调用）检查 `daily_note_fixture_images`/`bridge_observers`/`profile_fixture_seed` cfg、生产代码禁止 `crate::fixture::` 与夹具 Base64、默认/桌面 feature 不得启用 `fixture`；`scripts/check-windows.ps1` 的隐藏 `.windows` 阶段按文件隔离串行运行根/夹具真实窗口测试并清理临时目录与 `_capture_ui_*` 文件。
- 真实截图基线由 `./scripts/capture-ui.ps1 -Seeded` + `./scripts/check-ui-golden.ps1 -Exact` 验证，脚本负责固定 JS 时钟与 native 签到日期。
