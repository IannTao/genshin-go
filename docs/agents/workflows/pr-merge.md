# PR 合并与 Windows checks 门禁

`main` 只通过 PR 合并。全量检查不再由 worker 在本地跑完，而是由 CI 的 `Windows checks` 作为合并门禁。

## 标准流程

1. 在独立工作区分支（如 `IannTao/<issue>`）完成代码与针对性验证。
2. `git push` 分支，开 PR；标题带 `(#<issue>)`，正文写清改动、验证与缓存证据。
3. 等 `Windows checks` 变绿；同一 PR 再次 push 会取消旧运行，只保留最新一次。
4. 用 **squash** 合并 PR，提交标题保留 `(#<issue>)`。**不要**在本地 merge 或直推 `main`。
5. 合并后删除分支，并按需清理工作区。

## 本地与 CI 的分工

worker 本地只跑快速、针对性的检查：

- `./scripts/check-static.ps1`：格式、零宽字符、架构边界、UI 规范、版本一致性、协作文档链接。
- `cargo clippy --locked --workspace --all-targets -- -D warnings`。
- 针对改动 crate 的单元测试，例如 `cargo test --locked -p genshin-go-core <filter>`。
- 针对改动的 NSH 组件测试，例如 `nsh test App.test.tsx --filter <pattern>`。

全量 `./scripts/check-windows.ps1`（Rust 测试 + 两套 NSH 检查与测试）由 CI 执行。需要本地复跑时再单独运行，不要把它当作每次提交的默认步骤。

## 工作流能力

[.github/workflows/windows.yml](../../../.github/workflows/windows.yml) 当前提供：

- 触发：`pull_request` 与 `workflow_dispatch`（可手动重跑）。
- 并发：`windows-checks-${{ github.ref }}`，`cancel-in-progress: true`；同一 PR 的新推送取消旧运行。
- 超时：`timeout-minutes: 60`，避免卡死的运行长期占用 runner。
- 缓存：`Swatinem/rust-cache@v2`，`shared-key: windows-checks`，并开启 `cache-on-failure: true`。
- 日志：`check-windows.ps1` 的 stdout/stderr 通过 `Tee-Object` 写入 `check-windows.log`；失败时由 `actions/upload-artifact@v4` 上传为 `windows-checks-log`（保留 14 天）。
- 运行环境：GitHub Windows runner 的 `TEMP` 使用 8.3 短名（`C:\Users\RUNNER~1\...`），安装目录校验会规范化成长名，二者直接比较会在 runner 上失败。工作流在运行检查前把 `TMP`/`TEMP` 指向无短名别名的 `C:\gg-temp`，检查项本身不变。
- NSH：`./.github/actions/install-nsh` 固定安装 0.9.0 并校验 SHA-256，每次运行只安装一次。二进制体积小，直接用 action 下载即可，不再叠加 `actions/cache`，避免与 rust-cache 争用缓存配额。

## 缓存键与耗时量级

rust-cache 的键由 `shared-key`、runner OS/架构、rustc 版本以及 `Cargo.toml` / `Cargo.lock` / `rust-toolchain` / `.cargo/config.toml` 的哈希共同决定。因此：

- 仅改文档、测试或业务代码时，键不变，命中同一份缓存。
- 升级 Rust 或改动依赖锁文件时键变化，会重新构建受影响的依赖。
- 缓存按 ref 隔离：PR 首次运行通常从零构建；同一 PR 的后续 push 才能稳定命中。

量级参考：冷启动需要从零编译整个工作区，接近 1 小时；命中缓存后主要耗时是 Clippy、测试与 NSH 检查，通常降到十几到二十分钟。具体两次运行的耗时与 `Cache restored from key` 日志记录在对应 PR 描述中。

`cache-on-failure: true` 会让失败运行也保存缓存；缓存只是加速，干净 runner 仍能只靠源码从零跑通。

## 分支保护

`main` 的 required status check 为 `Windows checks`（工作流 job 的 `name`，也是 GitHub 上显示的 check 名称）。要求先开 PR 再合并，但**不要求审批人数**，适配单人维护。Dependabot PR 走同一门禁；`app-release.yml` 与 `nightly.yml` 不受影响。

如果 owner 需要在网页上核对或恢复设置：Settings → Branches → `main` 保护规则，勾选 **Require a pull request before merging**（Approvals 设为 0）与 **Require status checks to pass before merging**，并把 `Windows checks` 加入必选列表。

## 失败排障

先在失败运行的 Summary/Artifacts 下载 `windows-checks-log`，它包含 `check-windows.ps1` 的完整输出。需要重跑时用 Actions 页面的 **Run workflow**（`workflow_dispatch`），或向 PR 追加一次空提交；新运行会自动取消卡住的旧运行。
