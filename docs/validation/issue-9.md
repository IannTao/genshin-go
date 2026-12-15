# #9 预下载真机验收记录（2026-12-14 ~ 2026-12-15）

当前状态（2026-12-15 21:16）：#206（预下载分支发现）与 #212（下载总超时）修复后，已在真实游戏目录 `C:\Program Files\Genshin Impact\Genshin Impact Game`（7.2.0）完成 **7.3.0 预下载**，并验证：目标版本/大小展示、进度、块边界暂停、继续与断点续传、下载中关闭启动器后重启手动恢复、游戏运行中下载、下载完成不自动应用。暂存 104 个块共 **10,993,018,635 B** 与 `data-2\game-preload.json`（`phase=downloaded`）已保留，`config.ini` 仍为 `game_version=7.2.0`，游戏文件未改。

验收项 1、2 已满足并在 #9 勾选；第 3 项（更新正式发布后提示安装并复用资源）因 7.3 尚未发布未验证；第 4、5 项尚未在本轮完整覆盖，#9 保持打开。

## 2026-12-15 晚 第三次验收：#212 修复后的完整预下载

### 环境与产物

- 仓库：`C:\Users\tyc\orca\workspaces\Genshin-Go\9-2`，合并 `origin/main`（`2a3752f`，含 #212 修复 `a805332`）后的提交 `a8a5e0439bc91f30afaa6ec5ecdc3b2854027fa9`。
- 打包：`nsh package --target windows -o C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\out-3`（2026-12-15 20:40~20:47）。
- 测试副本：`...\gg-9\run-3\Genshin-Go\Genshin-Go.exe`，40,084,992 字节，SHA-256 `DA9E8CCDBFA4F124A3328F6B621F30C7DF1E2B956148F5CF72235DCFF9929F0F`；副本 `nsh/app.json` 仅改为 `id=com.example.genshingo.issue9acceptance3`、`singleInstance=false`；真实安装版启动器（pid 20496）未被关闭或操作。
- 检查用隔离数据目录：`...\gg-9\data-3`；续传用保留数据目录：`...\gg-9\data-2`（含上一轮 `game-preload.json` phase=downloading，指向保留暂存目录）。
- 证据目录：`C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\evidence-3\`。
- 游戏目录：`C:\Program Files\Genshin Impact\Genshin Impact Game`（`game_version=7.2.0`）。

### 1. 检查预下载通过

2026-12-15 20:47:16 非管理员用 `data-3` 点击「检查预下载」，界面显示：

- `当前版本 7.2.0 → 预下载版本 7.3.0（约 10.2 GB），官方当前版本 7.2.0`（10,993,018,635 B = 10.24 GiB，界面一位小数显示 10.2 GB）
- `可预下载 7.3.0，下载完成后不会立即安装`
- 按钮：`检查预下载`、`开始预下载`

证据：`evidence-3\game-after-check.png`、`ui-tree-game-after-check.txt`、`state-log.txt`（`check-passed-nonadmin`）。

### 2. 保留的 journal 恢复与续传

- 20:58:41 老板批准 UAC 后，提权操作脚本启动测试副本（pid 31068），读取 `data-2` 的 `downloading` journal：界面显示徽标 `预下载已暂停`、版本行 `当前版本 7.2.0 → 预下载版本 7.3.0（约 0 B）`、提示 `有未完成的预下载，等待手动继续`，按钮 `继续预下载`、`清理预下载`；等待 5 秒暂存仍为 1 个文件 129,234,240 B，未自动续传。
- 手动点击「继续预下载」：复用了已落盘的 129,234,240 B 第 1 块（进度直接 1%），第 2 块 358.3 MiB（`03b3acd6...`）通过流式 `.part` 下载成功（20:59:24 完成），随后依次完成第 3、4 块，进度到 6%。
- 证据：`evidence-3\restored-paused.png`、`ui-tree-restored-paused.txt`、`resume-started.png`、`ui-tree-resume-started.txt`、`state-log.txt`（`elevated-start-restored`、`restored-paused-after-5s`、`resume-started-5s`）。

### 3. 暂停与继续（断点字节对比）

- 20:59:50 点击「暂停预下载」后即时进入 `预下载已暂停`：提示 `预下载已暂停，已下载部分保留在暂存区，可继续下载（尚未写入游戏文件）`，进度 `已下载 6%（698.7 MB / 10.2 GB）`，按钮 `继续预下载`、`清理预下载`。
- 暂停瞬间暂存：6 个文件共 **792,282,637 B** = 5 个完整块 732,612,759 B + `.part` 59,669,878 B（`0fe8a421...part`，对应 63,464,721 B 的第 6 块）；等待 4 秒后仍为 792,282,637 B / 59,669,878 B，字节稳定。
- 点击「继续预下载」后，该 `.part` 从 59,669,878 B 补齐并重命名为完整块（字节正好增加 63,464,721 B，到 796,077,480 B），随后开始下一块 `.part`；进度 7%，未从零重下。
- 证据：`evidence-3\paused.png`、`ui-tree-paused.txt`、`paused-stable-4s`、`resumed-after-1s`、`resumed-after-4s`、`resumed.png`、`ui-tree-resumed.txt`、`state-log.txt`。

### 4. 关闭启动器后重启手动恢复

- 21:00:14 下载中（8 个 bundle 文件，共 856,120,857 B）通过 WM_CLOSE 正常关闭测试启动器，进程退出码 0；关闭后暂存保留 8 个文件 **890,691,097 B**（7 个完整块 856,120,857 B + `.part` 34,570,240 B `12ba0067...part`），journal 仍为 `phase=downloading`。
- 21:00:17 重新启动测试副本（pid 20620），进入「游戏管理」显示 `预下载已暂停`、`有未完成的预下载，等待手动继续`，按钮 `继续预下载`；等待 5 秒暂存保持 890,691,097 B（34,570,240 B `.part` 不变），没有自动恢复。
- 手动点击「继续预下载」后，`12ba0067...`（271,445,805 B）从保留的 34,570,240 B `.part` 补齐；21:01:04 暂存达 1,127,566,662 B（8 个完整块，进度 10%），继续下载后续块。
- 证据：`evidence-3\restarted-restored.png`、`ui-tree-restarted-restored.txt`、`restart-resumed.png`、`ui-tree-restart-resumed.txt`、`state-log.txt`（`before-close-while-downloading`、`closed-while-downloading`、`restarted`、`restarted-restored-after-5s`、`restart-resumed-after-2s`、`restart-resumed-check`）。

### 5. 游戏运行中下载与互斥观察

- 21:01:22 暂存 1,354,388,663 B 时，从「首页」点击「常规启动」，界面提示 `已请求启动游戏`；21:01:57 `YuanShen.exe`（pid 2520）启动。
- 游戏运行期间下载继续：21:02:04 暂存 1,744,011,333 B；21:02:15 暂存 2,000,506,181 B，界面显示 `游玩时间 · 游戏中 · 本次已玩 < 1 分钟`、预下载徽标 `预下载中 · 18%`、`已下载 18%（1.9 GB / 10.2 GB）`。
- 预下载进行中游戏管理页的「检查并更新」「开始校验」按钮不显示（修改类入口被隐藏，界面没有额外互斥提示文案）；「暂停预下载」可正常使用；启动游戏本身未被预下载拦截（预下载只写入独立暂存目录）。
- 证据：`evidence-3\game-launch-during-download.png`、`ui-tree-game-launch-during-download.txt`、`during-download-mutex.png`、`ui-tree-during-download-mutex.txt`、`state-log.txt`（`before-game-launch`、`game-launched-during-download`、`during-download-game-running`）。

### 6. 进度与下载完成（不自动应用）

下载期间各节点（`state-log.txt`）：21:03:26 24%（2,746,428,657 B）→ 21:05:07 36%（3,967,901,711 B）→ 21:06:51 46%（5,136,961,922 B）→ 21:08:46 58%（6,397,645,148 B）→ 21:10:42 70%（7,746,246,226 B）→ 21:12:36 81%（8,941,589,890 B）→ 21:14:37 95%（10,463,481,057 B）。

2026-12-15 21:15:38 完成：

- 暂存：104 个文件、**10,993,018,635 B**（与官方 `game` + `zh-cn` 清单总字节完全一致），无 `.part`；`data-2\game-preload.json` 为 `{"id":"1797333940564360300","directory":"C:\\Program Files\\Genshin Impact\\Genshin Impact Game","from_tag":"7.2.0","to_tag":"7.3.0","phase":"downloaded"}`。
- 界面：徽标 `预下载已下载，等待发布`；版本行 `当前版本 7.2.0 → 预下载版本 7.3.0（约 10.2 GB），官方当前版本 7.2.0`；提示 `预下载完成：7.3.0 已下载到暂存区，尚未安装，等待正式发布`；进度 `已下载 100%（10.2 GB / 10.2 GB）`；按钮 `检查预下载`、`清理预下载`，没有「安装更新」按钮。
- 游戏仍在运行（`YuanShen.exe` pid 2520，游玩时间 `游戏中 · 本次已玩 13 分钟`）；等待 10 秒后状态与字节完全不变，未自动应用。
- `config.ini` 仍为 `game_version=7.2.0`（SHA-256 `4E52014450ADCCB1C512D05C5098DFA49CC1A5B216817CCB047948C7DF4E887A` 未变）；`YuanShen.exe` 450,927,000 B、修改时间 2026-11-04 19:31:12 未变；`data-2` 无 `game-update.json` / `game-verify.json`，父目录只有本次 `.genshin-go-preload-1797333940564360300` 暂存目录。
- 证据：`evidence-3\completed.png`、`completed-stable.png`、`ui-tree-completed.txt`、`ui-tree-completed-stable.txt`、`state-log.txt`（`completed`、`completed-stable-10s`、`final-preserved`）。

### 7. 收尾与保留现场

- 结束后仅结束了本次启动的 `YuanShen.exe`（pid 2520），21:16:23 通过 `quit` 优雅关闭测试启动器并退出提权操作脚本；无残留测试/管理员进程，真实安装版启动器 pid 20496 未被操作。
- **未删除**暂存 `C:\Program Files\Genshin Impact\.genshin-go-preload-1797333940564360300`（104 块，10,993,018,635 B）、`data-2\game-preload.json`（`phase=downloaded`）、`data-206` 与 `evidence-3`；未应用 7.3.0、未触碰 #8。
- 小问题观察：重启恢复待续传状态与续传中，版本行显示「约 0 B」，完成时才恢复为「约 10.2 GB」（`ui-tree-restored-paused.txt`、`ui-tree-restart-resumed.txt`）；已记录，不影响续传与完成。

## 2026-12-15 19:24 第二次验收：#212 修复前（25 秒总超时阻塞，历史）

#206 修复后首次检查通过（`evidence-2\game-after-check.png`），UAC 提权后开始真实预下载：第 1 个 bundle 123.2 MiB 于 11.4 秒写入（129,234,240 B，进度 1%），第 2 个 bundle 358.3 MiB 因 `sophon.rs` 的 25 秒**总请求超时**覆盖整个响应体而连续 5 次超时失败，界面报「预下载失败：error decoding response body，未标记完成」（重试同样 143.9 秒失败）。官方 104 个 bundle 中 20 个大于 125 MiB、最大 358.3 MiB，按实测约 11 MB/s 无法在 25 秒内完成。已另开 **#212**（`a805332` 修复：8 秒连接超时 + 25 秒读空闲超时、流式 `.part`、Range 续传、块边界暂停、校验后发布），本次验收的 129,234,240 B 暂存即保留下来并在第三次验收中成功复用。

证据：`evidence-2\`（`download-started.png`、`state-while-pausing.png`、`retry-failed.png`、`ui-tree-retry-failed.txt`、`state-log.txt`、`elevated-operator.log`、`bundles-summary.txt`、`manifest-game.zst.bundles.json`、`manifest-zh-cn.zst.bundles.json`、`current-patch-predownload.json`）。

## 2026-12-14 第一次验收：#206 阻塞（历史）

官方 `getGameBranches` 已有 `pre_download` 7.3.0，`getPatchBuild(branch=predownload)` 返回 7.3.0（`patch_id=ukAf06wA16vM`），`game` + `zh-cn` 合计 10,993,018,635 B（10.24 GiB）、3,052 个文件、104 个 chunk。但当时启动器 `sophon.rs::release()` 只读 `main`，界面显示「当前版本 7.2.0，官方当前版本 7.2.0」「当前没有可预下载的版本，官方最新版本 7.2.0」，未创建 journal/暂存、未改游戏文件。已另开 **#206**（`a78aa66` 修复：读取 `pre_download` 分支及其凭据），本轮两次验收均复验通过。

证据目录：`C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\evidence-final\`（`game-after-check.png`、`ui-tree-game-after-check.txt`、`branches.json`、`patch-main.json`、`patch-predownload.json`、`official-api-summary.txt`、`preload-journal.txt`）。

## 后续

- 7.3.0 正式发布后，需验证更新提示、复用本次已暂存的 10,993,018,635 B 资源安装、应用阶段的运行/修改互斥与安装后启动（第 3 项，未勾选）。
- 本轮未改动产品代码；#197 的预下载写权限探测与双向互斥仍为独立票。非管理员点击「开始预下载」会直接报拒绝访问（Windows 错误 5）且无预下载提权按钮，实际验收通过老板批准的 UAC 启动提权测试副本完成。
