# NSH 测试接缝

`nsh test` 用无头运行器在进程内挂载根组件，测试文件是 `App.test.tsx`（隔离夹具为 `tests/.fixture/App.test.tsx`）。窗口、键盘、文件选择器与外部来源都需要按下面的既有接缝隔离；真实网络与真实系统对话框不参与根组件测试。

## 目录与状态隔离

- `scripts/check-windows.ps1` 每次运行前新建临时 `GENSHIN_GO_DATA_DIR`，运行后整体删除。单独运行 `nsh test` 时同样必须先设置该变量（见 `README.md` 的测试说明）。
- 应用数据目录决定 `settings.json`、`launcher.sqlite3`（含插件注入开关）、`Plugins/` 的位置；旧版 `plugins-state.json` 仅在首次打开时迁移进数据库，测试断言不会触碰用户本机状态。

## 外部来源离线化

需要固定第三方来源的测试，用「应用读取环境变量 → 环境变量指向仓库内夹具」的接缝，由 `check-windows.ps1` 注入绝对路径：

- 先例：`GENSHIN_GO_PLUGIN_CATALOG` 指向 `tests/data/plugin-catalog.json`，让「获取插件」预置仓库读取本地资产列表与 `tests/data/plugin-fufu-*.zip`，避免 GitHub 限流与网络波动。
- 先例：`GENSHIN_GO_CAPTURE_FIXTURE` 指向 `crates/core/src/capture/testdata/login_handshake.json`，内置抓包直接回放夹具帧，不启动真实 pktmon 提权 helper；未设置时走真实抓包。
- 先例：`GENSHIN_GO_ENCYCLOPEDIA_FIXTURE` 使用 `valid,corrupt,timeout` 响应序列回放资料包更新（`valid` 将内置基线重标为 7.3），配合 `GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH=off` 由根组件测试手动触发；该变量是响应序列而非路径。
- 实现方式：各外部来源在读取处检查环境变量；未设置时使用真实来源。路径类变量必须是绝对路径，相对路径直接报错（避免依赖进程工作目录）。
- 新增同类接缝时，同步更新 `check-windows.ps1` 的注入与还原，并在 `README.md` 测试小节登记。

## 文本输入与本地文件

- 测试直接用 `app.type("inventory-file", "tests/data/…json")` 输入**相对路径**：应用按进程工作目录（仓库根）解析，不需要文件选择器。先例：`inventory-file`、`uigf-file`、本插件的直链/本地路径输入。
- 原生文件选择器与确认框用 `app.onDialog(() => "确认删除…")` 桩，`app.dialogs()` 断言标题与按钮；键盘路径用 `app.keyboard.press("tab"/"enter"/"escape")`。
- 需要读取测试生成文件的路径时，从界面文案取回（如导出成功提示中的文件路径），再作为相对路径输入。

## 异步任务

- 根组件与测试共享同一个 tokio 兼容运行时：`spawn(async …)` 驱动的 Signal 更新用 `app.waitUntil(() => …)` 等待；`tokio::task::spawn_blocking` 可用（先例：`native_environment::account_work`、`plugins::remote::install_offscreen`）。
- 不要用固定 `app.wait(ms)` 等待结果；`wait` 只用于悬停提示等时间敏感的界面行为。

## 不可用接缝

- 不发起真实网络请求（GitHub、米游社、下载源）；如需验证响应处理，先做纯函数级单元测试（如 `plugins::remote::tests::page_fallback_extracts_unique_zip_assets_from_release_markup`）。
- 不依赖宿主机的游戏安装目录、真实管理员提权或真实进程注入；这类验证放在 `docs/validation/` 的实机记录中。
