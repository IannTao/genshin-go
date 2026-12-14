# #9 预下载真机验收记录（2026-12-14）

结论：**第 1 步「确认窗口」未通过，验收停在检查阶段。** 官方服务在 2026-12-14 已发布 7.3.0 预下载分支，但当前启动器只读取正式分支 `main`，界面显示「当前没有可预下载的版本，官方最新版本 7.2.0」，因此没有进入下载、暂停、续传、重启恢复和互斥验证。没有写入游戏目录，没有创建预下载暂存，没有应用任何更新。**验收项全部保持未勾选，#9 保持打开，等待 #206 修复后继续。**

## 环境与产物

- 仓库：`C:\Users\tyc\orca\workspaces\Genshin-Go\9-2`，提交 `5bce48b18fb2ff4170938a2fb55cda43f1745805`，`git status --porcelain` 为空。
- 工具链：`nsh 0.9.0 (24aaed6)`、`rustc 1.100.1 (20ddd0171 2026-11-25)`。
- 游戏目录：`C:\Program Files\Genshin Impact\Genshin Impact Game`，`config.ini` 中 `game_version=7.2.0`；当前用户对该目录和父目录的写探针均返回 `Access denied`，当前进程不是管理员。
- 启动器数据目录：`C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\data`，通过 `GENSHIN_GO_DATA_DIR` 隔离。
- 打包：`nsh package --target windows -o C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\out`（2026-12-14 20:45~21:04）。待验证启动器：`...\gg-9\run\Genshin-Go\Genshin-Go.exe`，40,015,872 字节，SHA-256 `87191C3F8199C18AACF74357E1FD4B8B815AF4FBE2E0D9D7F6B1B562E9E339EA`。
- 为避免与当前正在运行的真实安装版启动器（`%LOCALAPPDATA%\Programs\Genshin-Go`，真实数据目录）争用单实例，本次只把测试副本的 `nsh/app.json` 改为 `id=com.example.genshingo.issue9acceptance`、`singleInstance=false`；未改任何源码或打包产物，预下载检查逻辑与打包版一致。真实安装版没有被关闭或操作。
- 控制方式：Win32 `ShowWindow` 显示 NSH 窗口，UIA 读取无障碍树并点击按钮，`PrintWindow` 截图；数据目录、游戏目录均与上述一致。

## 官方服务事实（真实网络）

2026-12-14 20:39 请求 `getGameBranches`：

| 分支 | tag | package_id | 说明 |
| --- | --- | --- | --- |
| `main` | 7.2.0 | `8xfMve0uwQ` | 当前正式版本 |
| `pre_download` | 7.3.0 | `8xfMve0uwQ` | 官方预下载窗口，`diff_tags` 含 7.2.0 |

同一时间分别调用 `getPatchBuild`：

- `branch=main` 返回 `tag=7.2.0`。
- `branch=predownload` 返回 `tag=7.3.0`，`patch_id=ukAf06wA16vM`。

7.2.0 → 7.3.0 的预下载统计（官方 `stats["7.2.0"]`，仅启动器会保留的 `game` 与 `zh-cn` 两类）：

| 类别 | 压缩大小 | 文件数 | chunk 数 |
| --- | ---: | ---: | ---: |
| `game` | 10,502,123,443 B（9.78 GiB） | 2,871 | 96 |
| `zh-cn` | 490,895,192 B（467.9 MiB） | 181 | 8 |
| 合计 | **10,993,018,635 B（10.24 GiB）** | 3,052 | 104 |

原始响应：`evidence-final\branches.json`、`patch-main.json`、`patch-predownload.json`；汇总：`evidence-final\official-api-summary.txt`。

## 启动器检查结果

2026-12-14 21:11:25 在真实游戏目录上点击「检查预下载」：

- 目标版本：未展示。界面版本行是「当前版本 7.2.0，官方当前版本 7.2.0」。
- 结果文案：「当前没有可预下载的版本，官方最新版本 7.2.0」。
- 入口文案（点击前）：「检查预下载」；卡片说明为「将检查官方是否已发布可预下载的下一版本；下载只写入暂存区，不会立即安装」。
- 检查后没有出现「开始预下载」「可预下载 7.3.0」或资源大小。
- `game-preload.json` 不存在；父目录下没有 `.genshin-go-preload-*` 暂存目录，游戏目录也没有新增/修改文件。
- 因此暂停、继续、关闭重启恢复、下载完成不自动应用、游戏运行互斥等行为均未进入验证。

证据：

- 截图：`C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\evidence-final\game-after-check.png`（检查后）、`game-before-check.png`（检查前）、`home.png`（首页）。
- UIA 树：`ui-tree-game-after-check.txt`（包含版本行、结果文案和按钮状态）、`ui-tree-game-before-check.txt`、`ui-tree-home.txt`。
- 操作日志：`driver.log`；预下载日志/暂存快照：`preload-journal.txt`（`absence` / `stages: none`）。
- 打包日志：`C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\package.err.log`。

## 根因

当前代码只把正式分支当作预下载来源：

- `crates/workbench/src/game_install/sophon.rs` 的 `release()` 从 `getGameBranches` 中选择 `.main`，并在分支名不是 `main` 时报错；响应里的 `pre_download` 没有被反序列化或读取。
- `patch_build()` 使用这份 `main` 分支的 `package_id`/`branch`/`password` 调 `getPatchBuild`，因此拿到的是 `tag=7.2.0`，不是 `pre_download` 的 7.3.0。
- `crates/workbench/src/game_install/preload_windows.rs` 的 `discover()` 直接调用 `patch_build()`；`decide_preload()` 因此在已安装 7.2.0、正式版本 7.2.0、patch 目标 7.2.0 时判定为 `UpToDate`，UI 再按 `NotAvailable` 显示。

全仓检索 `pre_download`/`predownload` 只命中测试夹具与文档，没有产品代码读取该分支。这不是「官方没有预下载」，而是启动器读错了分支。

## 未执行项

- 未开始 7.3.0 预下载；未下载任何字节到暂存区。
- 未验证暂停/继续、关闭重启后手动恢复、下载完成不自动应用。
- 未验证游戏运行中下载、预下载期间启动/修改互斥。
- 未申请或触发 UAC；检查阶段不需要写入，也没有走到提权路径。
- 未应用 7.3.0 更新，未触碰 #8，未删除任何预下载资源。

## 后续

需先修复 #206「预下载检查未读取官方 pre_download 分支」（应使用该分支的 `package_id`/`branch`/`password` 取 patch build 与 stats），再由本票继续第 2、3 步。另 #197 已覆盖预下载的写权限探测与双向互斥，修复 #9 前需要一并满足。

当前状态：等待 #206 合并。工作区 `C:\Users\tyc\orca\workspaces\Genshin-Go\9-2`、测试副本 `...\gg-9\run\Genshin-Go`、隔离数据目录 `...\gg-9\data` 与证据目录 `...\gg-9\evidence-final` 均保留，未删除预下载资源；真实安装版启动器未被关闭。
