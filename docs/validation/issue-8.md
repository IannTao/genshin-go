# #8 增量更新真机验收记录（2026-12-16）

验收结论：**通过。** 使用 main `14e845d`（含 #197/#198/#213/#214/#215；#216 缓冲/批量 HDIFF13 I/O 与回退残留 `.tmp` 清理）合并后的工作区 `dc7e944` 打包 `out-6`，在真实 7.2.0 游戏目录 `C:\Program Files\Genshin Impact\Genshin Impact Game` 上复用 7.3.0 预下载暂存完成增量更新：applying 1,291 个目标文件 / 53,585,775,581 B 输出耗时约 204 秒，更新后 7.3.0 文件全量校验通过并可启动到登录界面。五项验收项全部通过并关闭 issue。

## 环境与产物

- 仓库：`C:\Users\tyc\orca\workspaces\Genshin-Go\9-2`，提交 `dc7e944811ad0ebf39642cb9333a5a5eb2535312`（merge `origin/main` `14e845d`）。
- 打包：`nsh package --target windows -o C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\out-6`（21:17:22）；exe 40,029,696 B，SHA-256 `B96E8DC2DDD29C8E0EA24A45838834C53D5EE2C8B072F2F19DE255F957BA62BC`。
- 数据目录：`...\gg-9\data-6`（复制自 `data-5`；保留 `data-2`/`data-4`/`data-5`）；通过 `scripts/dev-launch.ps1` 隔离启动；`nsh/app.json` 未改。
- 证据目录：`C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\evidence-6\`；详细预下载侧记录见 [issue-9.md](issue-9.md)。

## 验证过程与结果

### 1. 版本差异识别、正确增量包、复用暂存

- 官方 `main=7.3.0`（`diff_tags` 含 7.2.0）；恢复的 7.3.0 预下载暂存 104 块 10,993,018,635 B。检查预下载 17.8 s 显示 `7.3.0 已正式发布，预下载资源可直接安装（不会重复下载）`。
- 点击安装更新（21:20:04.680）后 `data-6\game-update.json` 创建，阶段 `downloading`；21:22:26 更新暂存 `.genshin-go-update-*` 有 `bundles` 104 个文件 10,993,018,635 B（全部复用暂存；此前 #216 修复前同流程 `fsutil hardlink list` 已证明与预下载暂存硬链接，见 `evidence-5\hardlink-reuse.txt`）。未重新下载 10 GiB；UI 100%。
- 增量更新与预下载共用 `download_bundles`/`update_with_seed` 传输与暂停续传引擎；共享引擎暂停/续传已由 #9 真机（块边界暂停、`.part` 保留补齐、重启手动恢复）与 #212 回环测试（慢响应/断连 Range 续传/暂停续传/超时）覆盖。
- 证据：`checked.png`、`ui-tree-elevated-checked.txt`、`apply-timeline.log`、`success-summary.txt`。

### 2. 运行中不应用；修改期间阻止对应目录启动

- 非管理员实例点「安装更新」触发 NeedsElevation 提示（`当前游戏目录需要管理员权限才能预下载：请以管理员身份重启启动器…`），老板点 UAC（`Genshin-Go.exe`）后提权实例 pid 33680 读取同一 `data-6`；经 PowerShell 7 UAC 提权 UIA 脚本手动点检查/安装。
- 21:23:40 进入 `phase=applying` 后，再次点首页「常规启动」被阻止并显示 `启动失败：游戏目录正在应用增量更新，请等待更新完成或回退后再启动`，当时 `config.ini` 仍 7.2.0（`mutex-apply-6.log`、`ui-tree-mutex-during-apply-6.txt`、`mutex-during-apply-6.png`）。
- 修复前同流程还实测了「游戏运行中点击安装 → 停在 `等待退出游戏后安装预下载`，退出后才进入 applying」（见 `evidence-5\waiting-for-game-exit.png`、`ui-tree-waiting-for-game-exit.txt` 与 issue-9.md 历史段）。

### 3. 应用耗时/进度与完成结果

`evidence-6\apply-timeline.log`：

| 阶段 | 时间 | 耗时/吞吐 |
| --- | --- | --- |
| 点击安装 | 21:20:04.680 | — |
| phase downloading | 21:20:05.802 | 0.81 s |
| phase applying | 21:23:40.198 | 距点击 215.21 s（应用前校验未变文件/备份准备） |
| phase verifying | 21:27:04.175 | **applying 203.98 s**（53,585,775,581 B / 1,291 文件 ≈ **262.7 MB/s**） |
| phase complete | 21:30:31.601 | verifying 207.43 s（更新后全量复检） |
| journal 清理/config 7.3.0 | 21:30:31.773 | 点击到完成共 626.78 s（约 10 分 27 秒） |

- `config.ini` `game_version=7.3.0`，SHA-256 `FB5AB5CF02C18780ECCF69F8F7A993F70084BD511B7549645527A167238E4FAE`；UI 显示 `已安装`、`当前版本 7.3.0 → 预下载版本 7.3.0（约 10.2 GB）`、`已安装到 7.3.0`（`ui-tree-installed-game-page.txt`、`installed-game-page.png`）。
- `game-update.json` 与 `game-preload.json` 均清理；`.genshin-go-update-*` 与 `.genshin-go-preload-*` 暂存目录均不存在。上次回退遗留的 `00101087.blk.genshin-go.tmp`（27,974,552 B）也已不存在（成功应用覆盖/重命名同一目标临时路径；未手工删）。
- 内置「开始校验」：`共检查 3052 个文件：缺失 0，大小不符 0，内容不一致 0，全部完整，无需修复`（`ui-tree-verified-final-73.txt`、`verified-final-73.png`）。
- 启动 7.3.0：首页「常规启动」→ `已请求启动游戏`、`游戏中 · 本次已玩 < 1 分钟`；`YuanShen.exe` pid 7556 于 21:36:48 启动，窗口标题 `原神`、Responding=true；随后结束测试游戏与抓包助手 35732，关闭测试启动器/提权脚本，无残留进程（`ui-tree-game-launched-73.txt`、`game-launched-73.png`）。

### 4. 失败/中断明确显示、不误报完成、回退可恢复（修复前同票记录）

- 修复前（`14e845d` 之前，21:21:18 中止 applying）实测：界面明确 `预下载失败：上次应用更新被中断。未标记完成，已回退到操作前状态`；4 个已替换文件恢复官方 7.2.0 MD5/大小、config 恢复原哈希、1214 个备份及更新暂存清理、预下载暂存保留。`#216` 新增 `remove_stale_temps` 回退清理与失败回滚测试。证据 `evidence-5\rollback-evidence.txt`、`abort-rollback.log`、#216 评论。
- 本轮成功路径未误报：完成前 `config.ini` 保持 7.2.0，`phase=complete` 在校验通过后才写入，完成后才清理 journal/暂存并显示已安装。

## 自动化/门禁记录

- #216 合并前仓库全量 `./scripts/check-windows.ps1` 通过（含缓冲/批量 HDIFF13 单测/吞吐与回退 `.tmp` 清理测试，协调者确认）。
- 本轮未修改产品代码；`docs/validation/issue-9.md`、`docs/validation/issue-8.md` 提交钩子静态检查通过；未在本工作区重跑全量 Rust/NSH 门禁，沿用 #216 合并门槛结果。

## #8 验收项状态

- [x] 从已有安装识别版本差异，获取正确增量包，支持下载暂停与恢复。——版本差异/正确增量包/暂存复用真机验证；共享下载引擎暂停/续传由 #9 真机与 #212 回环测试覆盖。
- [x] 游戏运行中可下载，退出后才应用；修改期间阻止对应目录启动。——修复前真机验证运行中等待退出；本轮真机验证 applying 期间启动被阻止并显示具体提示。
- [x] 更新后版本和文件有效，能启动目标版本；失败明确显示且不误报完成。——config 7.3.0、3052 文件全量校验通过、启动 7.3.0 到登录界面；失败/中断回退明确且不误报完成。
- [x] 通过已确认的 NSH 根组件交互边界验证本票可观察行为；纯逻辑按需补测试，平台或服务实际流程提供真实验证结果。——通过打包 NSH 根应用真实界面、真实官方服务与文件系统验证；实现批次含对应 NSH 交互/单元测试。
- [x] 运行与变更对应的 Rust 格式、NSH 检查及交互测试，交付时记录实际通过项与未完成项。——记录见上节。

**#8 通过并关闭。**
