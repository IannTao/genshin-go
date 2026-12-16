# #8 增量更新真机验收记录（2026-12-16）

验收结论：**部分通过，应用完成被 #216 阻塞，验收项均未勾选，issue 保持打开。** 使用当前 main（`b4334f9`，含 #197/#198/#213/#214/#215）打包的 `out-5`、隔离 `data-5`（复制自 `data-2`）与真实游戏目录 `C:\Program Files\Genshin Impact\Genshin Impact Game`（7.2.0），官方 `main` 已发布 7.3.0。预下载暂存 104 块 10,993,018,635 B 被增量更新全部复用且未重新下载；应用更新进入 `phase=applying` 后，`hdiff.rs` 逐字节无缓冲读写（约 0.085 MB/s，1,291 个目标文件共 53.6 GB）导致预计耗时数天，已另开 **#216**。中止后通过 update recovery 成功回退到 7.2.0。

## 环境与产物

- 仓库：`C:\Users\tyc\orca\workspaces\Genshin-Go\9-2`，提交 `14f43e568c847a34501a80fef8360854c6d2e1d6`（合并 `b4334f9`）。
- 打包：`nsh package --target windows -o C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\out-5`；exe 40,011,264 字节，SHA-256 `388386BC7A36208375BBE64C89D72B29EB011DA77E98883FD04035607FF93498`。
- 数据目录：`...\gg-9\data-5`（`GENSHIN_GO_DATA_DIR`，由 `data-2` 复制，原 `data-2` 保留）；通过 `scripts/dev-launch.ps1` 隔离启动；较重的提权验收使用同构建的提权实例。
- 证据目录：`C:\Users\tyc\AppData\Local\Temp\opencode\gg-9\evidence-5\`。
- 相关记录：#9 详细真机记录见 [issue-9.md](issue-9.md)；性能问题见 #216；下载超时修复见 #212。

## 已验证的真实行为

### 1. 版本差异识别与增量包复用

- 官方 `getGameBranches` `main=7.3.0`（`diff_tags` 含 7.2.0）。启动器恢复出已下载预下载任务（`phase=downloaded`），在提权实例点击「检查预下载」显示 `7.3.0 已正式发布，预下载资源可直接安装（不会重复下载）`（约 18.9 秒校验 104 块），出现「安装更新」。
- 点击「安装更新」后创建 `data-5\game-update.json`（目标 7.3.0，from 7.2.0），更新暂存 `.genshin-go-update-1797422512289238600\bundles` 的 104 个文件（10,993,018,635 B）全部与预下载暂存 `.genshin-go-preload-1797333940564360300\bundles` 硬链接；`fsutil hardlink list` 抽样确认同文件两条路径（`hardlink-reuse.txt`）。未重新下载 10 GiB。
- 证据：`checked.png`、`checked-bottom.png`、`ui-tree-checked.txt`、`hardlink-reuse.txt`、`state-log.txt`。

### 2. 游戏运行中不应用，退出后才应用

- 先用提权启动器「常规启动」启动 7.2.0 游戏 `YuanShen.exe`（pid 33828），再点「安装更新」。seed 校验（进度 42% → 100%）后 `game-update.json` 进入 `phase=waiting_for_exit`，界面徽标 `等待退出游戏后安装预下载`、侧栏 `等待退出游戏`，游戏运行期间未修改目标文件，`config.ini` 仍 7.2.0（`waiting-for-game-exit.png`、`ui-tree-waiting-for-game-exit.txt`、`state-log.txt`）。
- 游戏退出后更新进入 `phase=applying`，开始改写游戏目录。

### 3. 应用期间禁止启动对应目录

- 在 `game-update.json` 为 `phase=applying`（record 1319，config 仍 7.2.0）时点击首页「常规启动」，界面明确显示 `启动失败：游戏目录正在应用增量更新，请等待更新完成或回退后再启动`，未启动新游戏（`apply-blocked.png`、`ui-tree-apply-blocked.txt`、`mutex-apply.log`）。
- 日志：`mutex-apply.log`、`elevated-operator.log`。

### 4. 失败/中断明确显示且安全回退

- 发现 #216 性能阻塞后，按老板批准于 20:21:18 结束提权进程 23264 与抓包助手 27084。中止现场：`game-update.json` `phase=applying` records=1319；更新暂存 bundles 104 块 10,993,018,635 B、backups 1214 文件 46,143,099,997 B（含 config 备份）；4 个目标文件已替换成 7.3 内容，残留 `blocks/00/00101087.blk.genshin-go.tmp` 27,974,552 B；config 仍 7.2.0。
- 以提权实例恢复：点击增量更新「继续下载更新」被预下载未完成任务互斥拒绝（`更新失败：游戏目录有未完成的预下载任务，请先继续或清理预下载后再更新，未完成更新`）；随后在预下载卡点击「检查预下载」→「安装更新」触发 update recovery，界面显示 `预下载失败：上次应用更新被中断。未标记完成，已回退到操作前状态`。
- 回退结果：`game-update.json` 删除、`.genshin-go-update-1797422512289238600` 清理；4 个被替换文件大小/MD5 恢复为官方 7.2.0 原值；`config.ini` SHA-256 恢复 `4E52014450ADCCB1C512D05C5098DFA49CC1A5B216817CCB047948C7DF4E887A`、`game_version=7.2.0`；预下载暂存 104 块与 `game-preload.json`（`phase=downloaded`）完整保留。未手工删任何游戏文件；遗留 `00101087.blk.genshin-go.tmp` 27,974,552 B（待 #216/清理修复处理）。内置校验因已发布 7.3.0 而拒绝 7.2.0 校验。
- 证据：`abort-rollback.log`、`rollback-evidence.txt`、`game-update-before-abort.json`、`after-rollback.png`、`ui-tree-after-rollback.txt`。

## 未通过 / 未完成

- **#216 阻塞应用完成**：`crates/workbench/src/game_install/hdiff.rs` 逐字节无缓冲 I/O，53.6 GB 输出预计约 7 天；因此以下指标未得到：`config.ini` 变为 7.3.0、更新后 1,291 个文件完整校验通过、7.3.0 游戏成功启动、应用完成的成功提示。详见 `apply-performance.txt` 与 #216。
- 增量更新“下载暂停与恢复”本轮未单独走网络下载（复用了预下载暂存）；预下载阶段的暂停/续传已在 #9 验收。
- 失败路径只实测了「应用被中断 → 回退」：明确 FAILED 提示、回退到 7.2.0、不误报完成；未注入其他失败（空间不足/校验失败）真机场景。
- 自动化门禁（Rust/NSH 全量）本轮未在验收工作区重跑；仅 docs 提交钩子的静态检查通过。

## #8 验收项状态

- [ ] 从已有安装识别版本差异，获取正确增量包，支持下载暂停与恢复。——版本识别/复用通过；下载暂停恢复未单独实测（保持未勾）。
- [ ] 游戏运行中可下载，退出后才应用；修改期间阻止对应目录启动。——运行中不应用、退出后应用、应用期禁止启动已实测；保持未勾以待完整应用闭环。
- [ ] 更新后版本和文件有效，能启动目标版本；失败明确显示且不误报完成。——被 #216 阻塞，未得到 7.3.0 结果（保持未勾）。
- [ ] NSH 根组件交互边界与真实流程验收。——真实流程已部分实测；保持未勾。
- [ ] Rust/NSH 检查与交互测试记录。——本轮未重跑完整门禁；保持未勾。

**#8 保持 OPEN**；待 #216 修复后用新构建重验应用完成、校验与 7.3.0 启动，再决定勾选/关闭。
