# #9 预下载真机验收记录（2026-12-14 / 2026-12-15）

当前状态（2026-12-15）：#206 修复后「检查预下载」已通过并显示 7.3.0 / 约 10.2 GB；经老板批准 UAC 后已开始真实预下载，但被 **#212**（25 秒总超时套在整个响应体上，358.3 MiB 差分块在当前带宽下必然失败）阻塞。已保留 129,234,240 B 暂存与 `downloading` journal，`config.ini` 仍为 7.2.0，游戏文件未改。**验收项仍全部未勾选，#9 保持打开**，等待 #212 修复后续传验证。

## 2026-12-15 #206 修复后的复验与真实下载

### 环境与产物

- 仓库：`C:\Users\tyc\orca\workspaces\Genshin-Go\9-2`，合并 `origin/main`（`c51d2b5`，含 #193/#199/#191/#196）后的提交 `c558a478a3ccf2a85a7ff8e7c349bb8557860d12`；上一轮 #206 修复 `a78aa66` 已在其中。
- 打包：`nsh package --target windows -o C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\out-2`（2026-12-15 19:16~19:23）。
- 测试副本：`...\gg-9\run-2\Genshin-Go\Genshin-Go.exe`，39,894,016 字节，SHA-256 `328BDD9EFCF37FD3AC7C8723E5DC2E4B8BA88912BDD359967B70EFB70832990E`；与上一轮相同，只把副本 `nsh/app.json` 的 `id` 改为 `com.example.genshingo.issue9acceptance2`、`singleInstance=false`，真实安装版启动器未被关闭或操作。
- 隔离数据目录：`...\gg-9\data-2`（`GENSHIN_GO_DATA_DIR`）。
- 证据目录：`C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\evidence-2\`。
- 游戏目录：`C:\Program Files\Genshin Impact\Genshin Impact Game`（`game_version=7.2.0`）。

### 1. 检查预下载通过

2026-12-15 19:23:56 非管理员点击「检查预下载」，界面显示：

- `当前版本 7.2.0 → 预下载版本 7.3.0（约 10.2 GB），官方当前版本 7.2.0`（10,993,018,635 B = 10.24 GiB，界面按 `format_bytes` 显示一位小数 10.2 GB）
- `可预下载 7.3.0，下载完成后不会立即安装`
- 按钮：`检查预下载`、`开始预下载`

证据：`evidence-2\game-after-check.png`、`ui-tree-game-after-check.txt`、`state-log.txt`（`after-check-nonadmin`：journal 不存在、无暂存、config 7.2.0）。UAC 后提权实例再次检查（19:25:35）同样通过：`elevated-checked.png`、`ui-tree-elevated-checked.txt`。

### 2. 提权与开始真实下载

- 19:24:41 老板在 UAC 窗口批准 PowerShell 7（`pwsh.exe`）提权，操作脚本以管理员令牌启动测试副本（pid 24580）。
- 19:25:40 点击「开始预下载」；19:25:41 创建暂存目录 `C:\Program Files\Genshin Impact\.genshin-go-preload-1797333940564360300`。
- 19:25:52.415 第 1 个 bundle（`009fd693505ef998_8cbb1e67d8f39a5ef30ddd913e340ccb`，129,234,240 B / 123.2 MiB）写入完成，耗时约 11.4 秒（约 11.3 MB/s）。
- 19:26:14 界面进度显示 `已下载 1%（123.2 MB / 10.2 GB）`，暂存 1 个文件、129,234,240 B；侧栏/徽标显示「预下载中」。

证据：`evidence-2\download-started.png`、`ui-tree-download-started.txt`、`state-log.txt`（`download-progress-1`）、`elevated-operator.log`。

### 3. 下载失败（#212）

- 19:26:19 点击「暂停预下载」后，下载线程正在请求第 2 个 bundle，未能在断点边界返回暂停；随后界面进入失败态。
- 界面提示：`预下载失败：error decoding response body，未标记完成`；按钮变为 `检查预下载`、`重新预下载`、`清理预下载`。
- 19:29:55.35 点击「重新预下载」重试，19:32:19.21 再次以同一条错误失败（143.86 秒）；暂存字节始终为 129,234,240 B，没有生成第 2 个 bundle。
- 官方 7.2.0 → 7.3.0 清单（`game` + `zh-cn`，`evidence-2\current-patch-predownload.json`、`manifest-*.zst`）共 104 个 bundle、10,993,018,635 B；按 `BTreeMap` id 排序下载：
  - 第 1 块 123.2 MiB（实测 11.4 秒完成）；
  - 第 2 块 `03b3acd6af4c2ead_1e1556a8ccc42e13d9143de1d6cd638e` 为 **358.3 MiB**，25 秒内需要约 14.33 MiB/s 持续带宽，按实测速度需约 34 秒；
  - 104 块中有 20 块大于 125 MiB，最大 358.3 MiB。
- 根因：`crates/workbench/src/game_install/sophon.rs` 的 `HttpTransfer::new()` 设置 reqwest `.timeout(Duration::from_secs(25))`（总请求超时，覆盖整个响应体）；`get_once()` 读完整包才返回；`get_http()` 共 5 次尝试，间隔 0.5/2/5/10 秒，故 `5 × 25s + 17.5s = 142.5s`，与实测 143.86 秒吻合。只要单个 bundle 超过 25 秒即必然失败，重试无效。已另开 **#212**（`fix(game-install): 预下载 25 秒总超时导致 358 MiB 等大差分包必然失败`）。

证据：`evidence-2\state-while-pausing.png`、`ui-tree-state-while-pausing.txt`、`retry-1.png`、`retry-failed.png`、`ui-tree-retry-failed.txt`、`state-log.txt`（`during-pause-wait`、`retry-1`、`retry-1-after-25s`、`retry-failed`）、`bundles-summary.txt`、`manifest-game.zst.bundles.json`、`manifest-zh-cn.zst.bundles.json`。

### 4. 停止测试后的保留状态

2026-12-15 19:34:14 通过 WM_CLOSE 正常关闭测试副本启动器并退出提权操作脚本，无残留测试/管理员进程（真实安装版启动器未操作）：

- journal：`...\gg-9\data-2\game-preload.json`，内容为 `{"id":"1797333940564360300","directory":"C:\\Program Files\\Genshin Impact\\Genshin Impact Game","from_tag":"7.2.0","to_tag":"7.3.0","phase":"downloading"}`。
- 暂存：`C:\Program Files\Genshin Impact\.genshin-go-preload-1797333940564360300\bundles\009fd693505ef998_8cbb1e67d8f39a5ef30ddd913e340ccb`，**129,234,240 B 保留，未删除**，供 #212 修复后验证续传/断点恢复。
- 游戏目录：`config.ini` 仍为 `game_version=7.2.0`（SHA-256 `4E52014450ADCCB1C512D05C5098DFA49CC1A5B216817CCB047948C7DF4E887A`）；`YuanShen.exe` 450,927,000 B、修改时间 2026-11-04 19:31:12 未变；未应用 7.3.0、未触碰 #8、未删除任何预下载资源。
- 证据：`evidence-2\state-log.txt`（`before-graceful-shutdown`、`after-graceful-shutdown`）、`elevated-operator.log`。

### 5. 尚未验证

因 #212 在下载第 2 块时失败，以下项目尚未真实完成，验收项保持未勾选：

- 暂停并记录完整断点 → 继续从断点续传的字节变化（已尝试点击暂停，但下载在边界前失败，未得到 Paused 状态）。
- 关闭启动器重启后手动恢复。
- 游戏运行中下载与启动/修改互斥提示（老板已允许启动 YuanShen.exe，但本次未走到该步）。
- 下载完成不自动应用、暂存资源完整校验与最终字节核对。

## 2026-12-14 第一次验收：#206 阻塞（历史记录）

结论：**第 1 步「确认窗口」未通过。** 官方服务在 2026-12-14 已发布 7.3.0 预下载分支，但当时启动器只读取正式分支 `main`，界面显示「当前没有可预下载的版本，官方最新版本 7.2.0」，因此没有进入下载、暂停、续传、重启恢复和互斥验证。

### 官方服务事实（真实网络）

2026-12-14 20:39 请求 `getGameBranches`：`main` tag 7.2.0、`pre_download` tag 7.3.0（package_id `8xfMve0uwQ`）；`getPatchBuild(branch=main)` 返回 7.2.0，`getPatchBuild(branch=predownload)` 返回 7.3.0（`patch_id=ukAf06wA16vM`）。

7.2.0 → 7.3.0 预下载统计（`game` + `zh-cn`）：10,502,123,443 B + 490,895,192 B = **10,993,018,635 B（10.24 GiB）**，3,052 个文件、104 个 chunk。

### 启动器检查结果与根因

2026-12-14 21:11:25 在真实游戏目录点击「检查预下载」，界面显示「当前版本 7.2.0，官方当前版本 7.2.0」「当前没有可预下载的版本，官方最新版本 7.2.0」；journal 不存在、无暂存、游戏文件未改。

根因：`sophon.rs` 的 `release()` 只读 `.main`，`patch_build()` 使用 main 凭据，`preload_windows.rs::discover()` 因此拿到 7.2.0 并判定 `UpToDate`；已另开 **#206** 修复（`a78aa66`，2026-12-14 已合并且本轮复验通过）。

证据目录：`C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\evidence-final\`（`game-after-check.png`、`ui-tree-game-after-check.txt`、`branches.json`、`patch-main.json`、`patch-predownload.json`、`official-api-summary.txt`、`preload-journal.txt`）；第一次打包日志 `...\gg-9\package.err.log`。

## 后续

- 等待 **#212**（25 秒总超时）修复并合并；之后在本工作区合并 main、重新打包，复用当前保留的 129,234,240 B 暂存与 `data-2` journal 继续验证断点续传、暂停/继续、关闭重启手动恢复、运行中互斥与完成不自动应用。
- #197 仍覆盖预下载写权限探测与双向互斥；本轮已确认 Program Files 下非管理员点击「开始预下载」直接报拒绝访问（Windows 错误 5）且没有预下载提权按钮，实际验收通过老板批准的 UAC 启动提权测试副本完成。
