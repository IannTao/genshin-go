# Issue tracker: GitHub

仓库：IannTao/genshin-go。
使用 gh CLI；命令显式指定 --repo IannTao/genshin-go，
不依赖当前目录的 Git remote。

- Windows 默认沙盒下 `gh` 需读取 `%APPDATA%\GitHub CLI` 与网络，直接以 `BypassSandbox: true` 执行（保持字面量参数与固定 `gh issue` / `gh api` 前缀以便授权复用）；查询公开 GitHub 仓库或 Release 资产时直接使用已认证的 `gh api` / `gh release`，替代易触发共享 IP 403 限流的未认证 `curl`。
- 读取 Issue 时使用 `--json number,title,state,url,labels,body,comments`，避免 Windows 非 TTY 下 `gh issue view` 返回空输出。
- 新规格拆分子任务时，用 `./scripts/publish-subissues.ps1 -Parent <父Issue号> -PlanPath <plan.json>` 预览，确认后加 `-Apply` 单次完成查重恢复、拓扑建票、`sub_issues` 挂载、`blocked_by` 原生依赖与全量回读核验（临时 `plan.json` 与票稿存放在会话 `.scratch/` 目录）。
- 推送分支时若 SSH 22 端口受限，改用 `git -c credential.helper= -c "credential.helper=!gh auth git-credential" push https://github.com/IannTao/genshin-go.git <branch>`。
- 多 Issue 并行开发时，每个 Issue 在独立 `git worktree` 中修改与验证，合并后及时清理失效 worktree（`git worktree prune`）。
- worktree 构建必须通过 `./scripts/dev-launch.ps1` 使用隔离数据目录启动，不得以默认数据目录运行或干扰真实用户实例；详情见 [docs/dev-isolation.md](../../docs/dev-isolation.md)。
- 发布规格或任务：创建 GitHub issue。
- 创建前检查已有 issue，避免重复发布。
- 多行正文写入 UTF-8 文件，通过 --body-file 提交。
- 读取任务时包含正文、标签和评论。
- 标签使用 triage-labels.md 中的映射。
- 子任务优先使用 GitHub sub-issues；不可用时使用父子链接。
- 阻塞关系优先使用原生依赖；不可用时记录 Blocked by。
- wayfinder 使用主 issue 保存探索地图，子 issue 保存任务；
  领取时分配执行者，完成时记录结论、关闭任务并更新主 issue。

PRs as a request surface: no.

## 一期任务的批量维护

在仓库根目录用 PowerShell 7.2 或更新版本运行。修改标题、正文或前置任务时，更新 `docs/specs/launcher-tickets/` 中的 `publication-plan.json` 和对应票稿。取消任务时保留 T 编号，设置 `status` 为 `cancelled` 并移除相关依赖。正常完成任务按下节回写 GitHub，当前核验会识别 `completed` 状态。

- `./docs/specs/publish-launcher-tickets.ps1` 预览差异。确认后加 `-Apply` 写入 GitHub。创建中断后用同一命令重跑，脚本按 T 编号找回已创建的票，并在整批成功后原子保存完整映射。
- `./docs/specs/verify-launcher-tickets.ps1` 只读检查当前计划、子任务关系、正文和原生依赖。已勾选的验收项保留进度，取消票保留原正文。首次发布快照独立保存。

## Issue 完成回写

1. 在对应的 GitHub Issue 下发表评论，简述交付结果、实际执行的验证及其结果。有验收清单时，勾选已经验证通过的条目。
2. 全部验收条件满足后，以 `completed` 原因关闭该 Issue。仍有未满足的条件时，保持打开，并在评论中说明剩余事项及原因。
3. 回读该 Issue，确认评论和状态已同步，在交付说明中附上 Issue 链接。同步失败时说明具体错误和待回写内容。

## 安全读写正文

正文编辑必须走 UTF-8 安全路径。PowerShell 直接 `gh api … --jq .body | Out-File` 会按本地代码页解码 gh 的 UTF-8 输出，中文正文会被写成乱码，且勾选数量等结构性校验无法发现该损坏。

- 导出待编辑正文：`./scripts/update-issue-body.ps1 -Issue <号> -Export .scratch/issue-<号>.md`。
- 勾选验收项：`./scripts/update-issue-body.ps1 -Issue <号> -Tick "<条目中的唯一短语>"`（可重复；脚本导出、勾选、回写并回读校验，勾错或找不到条目时非零退出）。
- 手写整篇正文：`./scripts/update-issue-body.ps1 -Issue <号> -BodyFile .scratch/issue-<号>.md`。
- 只演练不改库：加 `-DryRun`。
- 回写后必须确认：正文不含 `U+FFFD`、回读内容与发布内容一致、目标条目出现在 `- [x]` 行；脚本已内置这些检查，绕过脚本时需手动复核。

## 输出编码与 REST 读取

- 仓库脚本在调用 `gh` 前把控制台输出编码设为 UTF-8。交互式 PowerShell 直接解析 `gh` JSON 前也先执行 `[Console]::OutputEncoding = [Text.UTF8Encoding]::new()`，否则中文正文会按本地代码页解码，`ConvertFrom-Json` 可能失败。
- Issue 详情与子任务列表优先用 REST `gh api repos/IannTao/genshin-go/...`；`gh issue view` 走 GraphQL，本机网络下出现过 EOF。
- PowerShell 调用 `gh api --jq` 时一律用单引号包裹过滤器（如 `--jq '{number,title}'`），避免双引号被拆分为多个参数。
- `publish-subissues.ps1` 对只读请求做有界重试；写请求不在单次运行内重试，失败后重跑脚本，按标题与计划编号恢复。

