# Genshin-Go

On Windows, use **首页** to confirm an existing installation and launch the game. **管理游戏** opens **游戏管理** for directory changes and downloads. Open **米游社** for account authorization and community sign-in, or **已拥有角色** to manage local UID data spaces.

Open **祈愿分析**, **背包仓库**, or **成就管理** from the sidebar to work with data for the
selected UID. Open **系统设置 → 资料库** to check for encyclopedia updates, toggle
automatic startup checks, reset the downloaded pack, or manage the local image cache.

Open **系统设置 → 常规 → 启动与窗口** to choose what closing the main window does.
**退出应用** (the default) ends the launcher as before; **最小化到托盘** hides the
window and keeps the app running, with **显示主窗口** and **退出** in the tray menu.
The same card toggles Windows login startup. Its switch reads the system login item
each time it is shown and on **刷新状态** instead of caching a value in
`settings.json`; development runs explain that only the packaged app can register it.
The launcher starts on **显示首页** and does not offer direct game startup from Settings.

## Logs and local diagnostics

The launcher writes local logs to `%LOCALAPPDATA%\Genshin-Go\logs\`. Windows runs
the app as a GUI process, so stderr is not visible; every record goes to a file
instead. Development builds also keep writing to stderr. Logs rotate at local
midnight and whenever one file reaches 4 MiB, and the newest 7 files are kept.
`RUST_LOG` overrides the saved level for development runs.

Logs never leave this machine: there is no upload, telemetry, or crash
reporting. Before a line reaches disk it is redacted with the same rules used by
the diagnostics export: `Cookie` / `Set-Cookie` / `Authorization` /
`Proxy-Authorization` values, `stoken` / `cookie_token` / `ltoken` / `ltuid` /
`account_id` values, bearer tokens, complete 9- or 10-digit UIDs, and proxy or
host:port addresses become `[REDACTED]`, `[UID]`, or `[ADDRESS]`.

In **系统设置 → 常规 → 数据与缓存**, the log directory is shown with
**打开日志文件夹**, and **导出诊断包** asks where to save a local ZIP. The
archive contains the newest redacted logs plus `environment.json` (application
version, system version, data directory size, encyclopedia pack version, and
update status) and a README explaining the privacy rules. The archive is only
written to the location you choose.

**高级选项** starts collapsed. It switches the log level between error, warn,
info, and debug; `log::set_max_level` applies the change immediately, so no
restart is needed. **重置更新状态** removes `updates/state.json` after a
confirmation and keeps downloaded archives; the reset takes effect the next
time the launcher starts.

## Windows plugin management

Open **插件管理** and enable **启用注入** to manage local game plugins under the
launcher data directory's `Plugins` folder. Each plugin lives in its own
sub-directory with an entry `.dll` and a `config.ini` describing its name,
version, developer and entry file. Use each card's switch to enable or disable
one plugin independently (newly installed plugins default to enabled), and
**删除** to remove it.

Use **获取插件** in the toolbar to install plugins without manual copying. The
dialog lists the latest `.zip` assets of the preset release
[FufuLauncher--Plugins](https://github.com/FufuLauncher/FufuLauncher--Plugins/releases/tag/Plugins)
with one-click download; if the GitHub API is rate limited or unreachable, the
launcher falls back to parsing the release page, and reports a clear error
without blocking the other import paths. Enter a custom HTTP(S) `.zip` URL or a
local `.zip` path in **直链导入**, or pick a local `.zip` archive in **本地导入**.
Archives are unpacked in a temporary staging directory that supports both a
single wrapper folder and a flat root layout; entries with path traversal are
rejected, and packages without an entry `.dll` or `config.ini` are reported and
cleaned up without touching installed plugins.

Reinstalling or updating a plugin with the same directory name replaces its
program files and merges `config.ini`: `[General]` metadata follows the new
package, sections shared with the previous install keep your stored values,
brand-new sections keep the plugin defaults, and sections removed upstream
disappear. Setting the `GENSHIN_GO_PLUGIN_CATALOG` environment variable to an
absolute catalog JSON file (with `name` plus `path` or `url` entries) pins the
preset repository to that file instead of GitHub.

### Built-in in-game agent

The first-party read-only agent lives in `crates/agent/` and is built as a `cdylib`.
Run `./scripts/build-agent.ps1 -Release -Destination <launcher directory>` to
stage it at `<launcher directory>/GenshinGoAgent/GenshinGoAgent.dll`. When
**启用注入** and the built-in **游戏内代理（圣遗物穿戴）** entry are both enabled,
the launcher injects that install-directory binary before user plugins. It never
loads a same-name file from the user `Plugins` folder and never downloads an
agent from the network.

The agent listens only on the private local named pipe with a current-user-only
ACL and serves the protocol in `crates/proxy-protocol/`. `cargo run -p
genshin-go-workbench --example proxy_probe` dumps its read-only handshake, status, characters, artifact
warehouse, and equipment; add `--watch-events` to wait for UID, scene, and team
events. The agent keeps the game snapshot fail-closed when the running client
build has no verified live reader: it reports the real build and never
fabricates character, artifact, scene, or team data. Real-client enumeration and
event validation are recorded in
[docs/validation/issue-84.md](docs/validation/issue-84.md).

When **启用注入** is active and at least one valid plugin is enabled, the home
launch button updates to **启动游戏（已启用注入）**. Clicking it prepares
built-in packet capture first, creates `YuanShen.exe` suspended with
administrator privileges, injects each enabled plugin's entry `.dll` in
case-insensitive directory alphabetical order (skipping individual failures),
resumes the game, and passes the single process handle to the active capture
session.
If elevation is cancelled or suspended injection fails, the launcher silently
falls back to a single-instance normal launch without blocking dialogs. Both
`Plugins/` and plugin toggle state remain device-local and are not part of UID
data spaces or MiYouShe authorization.

## Windows owned character sync

**普通启动** uses built-in packet capture (**内置抓包**) as the sole sync
source for owned characters, weapons, artifacts, materials, and achievements.
On launch, the elevated packet capture helper starts listening for game login
and inventory traffic; approve the Windows administrator prompt if it appears,
or cancel the prompt to launch the game normally without capture. See
[ADR-0012](docs/adr/0012-builtin-packet-capture.md) and the
[parent capture spec](https://github.com/IannTao/genshin-go/issues/64) for
capture design decisions.

While capture is preparing, choose **直接启动游戏** to skip capture and
launch the game immediately, or let the 15-second preparation window time out to
proceed with launch. Once started, each arrived category is archived per actual
in-game UID without changing your currently selected UID tab, and **取消本次同步**
stops waiting for remaining categories while preserving any categories already
saved. Open **已拥有角色** and select the UID used in the game to view its saved
owned characters (`数据来源：内置抓包`), progression, constellation, talent
levels, source time, and local receipt time.

## Windows game data tables

The built-in capture pipeline translates game IDs with a self-hosted mapping
subset. The launcher refreshes `game-data-v2.json` from the `game-data` GitHub
release at most once every 24 hours, keeps the last valid copy under
`<app data>/game-data-v2.json`, and falls back to the bundled
`assets/game-data-v2.json` on the first offline run. Failed refreshes and invalid
catalogs leave the previous cache untouched; missing mappings are reported as
category warnings while the rest of the captured data is still saved. The legacy
`game-data.json` asset stays published for older clients but is not read by this
build. The three upstream sources are checked daily at 18:00 Asia/Shanghai by
the `Update game data` workflow, which regenerates and commits `assets/` only
when an upstream changed; see [game data distribution](docs/game-data.md),
[docs/genshin-db.md](docs/genshin-db.md) and
[data repository generation](docs/genshin-data-repository.md) for the
generation, publishing, manual trigger, compatibility, and rollback commands.

## Windows installation

Genshin-Go ships in two forms, both from the fixed `app` (stable) and `app-beta`
(beta) release tags:

- **Portable zip** (`Genshin-Go-<version>-windows-x86_64.zip`): unpack anywhere
  and run `Genshin-Go.exe`. This stays the payload for in-app updates. Both the
  portable package and the setup carry the TSX launcher, `nsh/bundle.nshc`
  QuickJS bytecode bundle, `nsh/app.json` / `nsh/assets/nsh-updater.json`,
  `nsh/icon.ico` and `GenshinGoAgent/GenshinGoAgent.dll`.
- **Setup** (`Genshin-Go-Setup-<version>.exe`): per-user installer built from
  the Inno Setup script `nsh package` generates, installed to
  `%LOCALAPPDATA%\Programs\Genshin-Go` without administrator rights. It adds a
  Start menu shortcut (desktop shortcut optional) and an entry in Windows
  **Apps & features**, upgrades in place and uninstalls. User data stays in
  `%LOCALAPPDATA%\Genshin-Go` and survives upgrades and a default uninstall.

Silent install uses Inno Setup's `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`
(`/DIR="<dir>"`, `/TASKS="desktopicon"` when needed); a silent uninstall keeps
user data unless `/DELETEUSERDATA=1` is passed and the GUI uninstaller asks
before deleting it. Neither the portable executable nor the setup is
code-signed: a SmartScreen warning on first run is expected, and the published
`.sha256` file only helps confirm the download is intact. The installer choice,
exact paths, uninstall behavior and build commands are documented in
[docs/app-installer.md](docs/app-installer.md).

## Windows launcher updates

The launcher itself is published from the fixed `app` (stable) and `app-beta`
(beta) release tags, each with a rolling `latest.json` and one versioned
`Genshin-Go-<version>-windows-x86_64.zip` plus `Genshin-Go-Setup-<version>.exe`.
Both channels use a fixed `1.1.0` prefix with Asia/Shanghai dates: stable
builds are `1.1.0-<yyyyMMdd>` (same-day reruns `.2`, `.3`, …) and beta builds
are `1.1.0-<yyyyMMdd>.<n>`. Version changes go through
`scripts/set-version.ps1`, and `scripts/check-static.ps1` keeps `nsh.json`,
both package manifests and `Cargo.lock` in sync. The nightly workflow
automatically publishes `main` to `app-beta` with the next strictly higher
`1.1.0-<yyyyMMdd>.<n>` version when needed, reusing the release pipeline and
never taking the repository's Latest release. The release workflow, manifest
format, read-back checks and the residual risk of unsigned builds are
documented in [docs/app-update.md](docs/app-update.md).

## Windows achievement progress

Create or switch UID data spaces in **已拥有角色**, then open **成就管理** to browse the offline
Simplified Chinese achievement catalog. Search by name or ID and use **标记完成** or
**取消完成** to update the selected UID's completion status. Multi-stage achievements
show the stage and its target value. Changes are saved in
local SQLite and work without signing in. Manual edits keep any recorded numeric progress.
The catalog contains 1,909 IDs from the [genshin-db v5.2.16 release for game version 7.2](https://github.com/theBowja/genshin-db/releases/tag/v5.2.16).

To exchange [UIAF v1.1 files](https://uigf.org/zh/standards/uiaf.html), select a JSON file
or enter its path, choose the destination UID, and review additions, updates, duplicates,
and conflicts before clicking **备份并确认导入**. Imported records for IDs outside the
catalog appear with their IDs.

The merge keeps the strongest completion status, the greatest progress, and the earliest
known completion time from completed records. Reimporting identical data leaves progress
unchanged. Backups and exports appear under `achievement-backups` and `achievement-exports`
in the launcher data directory. They include `info.uid` as optional metadata so the
launcher can identify the destination on reimport. A file without that field always
requires an explicit UID selection. Missing completion times use the UIAF unknown-time
value.

## Windows inventory snapshots

Open **背包仓库** to browse weapons, artifacts and materials for the selected game
UID. Select a category to see its latest available snapshot, or use **背包快照历史**
to view an older snapshot. Each view shows the original collection time and labels
the source as **内置抓包导入**.

All inventory data comes from the built-in packet capture during an ordinary
launch. There is no GOOD file importer and no 米游社 material sync. Each captured
batch replaces the categories it contains, keeps the last snapshot for missing
categories, and writes a restorable backup to `inventory-backups` in the launcher
data directory.

Weapon, artifact and material names come from the Simplified Chinese game data
pack. **查看资料** opens the matching **游戏资料库** detail and returns to the same
inventory category. Keys or items missing from the pack are shown unchanged with
**暂无对应资料** and no detail link.

## Windows character growth plans

Open **已拥有角色 → 养成计划 → 角色养成计划**, choose a UID, and search for a character. Enter
the current and target level, completed ascension phase (0–6), and base levels
for normal attack, elemental skill and elemental burst. A character at 20/20
has phase 0, and a character at 20/40 has phase 1. The panel shows the required
materials and compares each shortfall with the selected UID's latest built-in
capture material snapshot. Click **保存养成计划** to save the plan. Saved plans
reopen without signing in. **删除历史记录** clears the selected UID's plans.

The planner calculates character EXP from the start of the entered level. It
rounds each segment ending at an ascension cap or the target level up to a whole
1,000 EXP book unit, and estimates 1 Mora per 5 EXP in that total. In-game
costs can vary with existing EXP and the books you use. See the
[official notes on EXP overflow](https://genshin.hoyoverse.com/en/news/detail/125553).
Traveler forms have separate plans for their separate talents. Each form's calculation uses
the level and ascension you enter for that plan, which you can update after
advancing Traveler in the game.

The offline Simplified Chinese catalog uses the character and talent costs in
[genshin-db v5.2.16 for Genshin Impact 7.2](https://github.com/theBowja/genshin-db/releases/tag/v5.2.16)
under the [bundled MIT notice](assets/encyclopedia-LICENSE.txt).
The experience curve comes from the [per-level progression table](https://github.com/devesh-anand/genshin-api/blob/586626c333cffa8c4eeb3e78a40bf642d0abbdb9/data/progression.json)
and uses the [official 95/100 rules](https://genshin.hoyoverse.com/en/news/detail/159349)
for levels above 90.

## Windows weapon growth plans

Open **已拥有角色 → 养成计划 → 武器养成计划**, select a UID, and search by weapon name or ID.
Enter the current and target level and completed ascension phase. For example,
20/20 is phase 0 and 20/40 is phase 1. One- and two-star weapons cap at level 70
and phase 4. Standard three- to five-star weapons cap at level 90 and phase 6.
For the Exaiphanes Blade, use the displayed quest levels. Its progression is
unlocked through the story and Statues of The Seven in Snezhnaya.
[Version 7.0 update details](https://weibo.com/ttarticle/p/show?id=2309405330984475427108)

The remaining requirements use the selected UID's latest built-in capture
material snapshot. **保存养成计划** saves the plan. **删除历史记录** clears that
UID's character and weapon plans.

The planner starts at the beginning of the entered level. It rounds each segment
ending at an ascension cap or the target level up to 400 EXP and estimates 1 Mora
per 10 EXP in the rounded total. For example, raising a White Tassel from level 1
to level 21 needs 60,400 EXP, rounded to 60,800 EXP. With the first ascension,
the plan requires 11,080 Mora and 2 Luminous Sands from Guyun.

The Simplified Chinese names and ascension costs come from
[genshin-db v5.2.16 for Genshin Impact 7.2](https://github.com/theBowja/genshin-db/releases/tag/v5.2.16)
under the [bundled MIT notice](assets/encyclopedia-LICENSE.txt). Weapon EXP
curves use the [per-level game data](https://gitlab.com/GuraFoundation/YuanShenResources/-/blob/6044f5aae7dd79fbbe15c5748ef99b654f6132b7/ExcelBinOutput/WeaponLevelExcelConfigData.json).
The Exaiphanes Blade's level milestones use its
[enhancement table](https://gitlab.com/GuraFoundation/YuanShenResources/-/blob/6044f5aae7dd79fbbe15c5748ef99b654f6132b7/ExcelBinOutput/WeaponQuestSnezhnayaEnhanceExcelConfigData.json).

## Windows inventory stock for growth plans

Both growth planners read the selected UID's latest built-in capture material
snapshot. The editor shows the original capture time and read-only quantities; a
missing material has zero stock. There is no manual or imported stock mode. Use
the material link to open **游戏资料库** details and return to the plan.

The offline material lookup matches game IDs to good keys from the
[Genshin Optimizer material ID map](https://github.com/frzyc/genshin-optimizer/blob/f24bcb82f650ff755af9ed47956a91809f142772/libs/gi/dm/src/dm/material/MaterialExcelConfigData_idmap_gen.json).

## Windows account authorization

The launcher uses the [UIGF Rust SDK](https://github.com/UIGF-org/mihoyo-api-sdk) for Passport App QR login and session verification. After confirmation it exchanges the SToken for account cookies and checks that the account has a unique official mainland-China Genshin UID before storing the authorization.

Use **扫码添加米哈游账号** to create a new QR code and confirm it in 米游社. The UI shows scanning, confirmation, expiry, cancellation and network errors. Expired codes can be refreshed. The launcher stores one authorization in `%LOCALAPPDATA%/Genshin-Go/launcher.sqlite3`, with the Cookie encrypted using current-user Windows DPAPI. Reopening restores the account and its verified UID. In **管理授权**, choose **检查授权** to check the saved account. Choose **重新扫码** on the 米游社 page to renew it with the same account and UID. Sign in to the game in the official client after clicking **普通启动**. Authorization is not portable between Windows users or computers.

Scan authorization sets up a data space for the game UID verified by 米游社 and keeps any existing space selection. To add another character in **已拥有角色**, enter its game UID and choose **创建 UID 数据空间**. You can create and switch spaces without signing in. The launcher restores the selected space on reopening. See the [T04 validation record](docs/validation/t04.md).

The launcher assigns one device ID to the local database and reuses it for refreshed QR codes, new scans and authorization requests after reopening.

Upgrading from the multi-account version removes its saved authorizations. You can switch between existing UID data spaces before scanning again. To verify the upgrade with isolated Windows data, run `./docs/validation/issue-32-windows.ps1` in PowerShell 7.2 or later. Add `-LiveScan` to verify a real scan and two restarts. The script removes its temporary directory after a successful run. Use `-KeepData` to retain it for inspection. A failed run leaves the directory in place for diagnosis.

In **管理授权**, choose **移除账号** and confirm the displayed account to remove its 米游社 authorization. Automatic sign-in requires authorization again. The UID spaces and their records stay available. Scanning again verifies the account's game UID and links it to the existing space.

To clear local records, select the UID in **已拥有角色**, open **资料管理**, and choose **删除历史记录**. Confirm the full UID displayed to clear every category of local history for that UID. The UID space, other UIDs' records, backup and export files, and 米游社 authorization stay available. Keyboard users can Tab through controls in reading order; in both Windows confirmation dialogs, Tab stays inside the dialog, Enter defaults to **取消**, Esc returns safely, and focus returns to the trigger button.

## Windows MiYouShe sign-in

The sole saved 米哈游账号 is the sign-in account. The launcher shows **社区签到（米游币）** and checks for the day's unfinished community sign-in when opened, at Beijing midnight, and after Windows resumes. Switch UID data spaces independently. The launcher only runs checks while it is open.

Open **米游社** to see the current 米哈游账号, today's sign-in result, and the **社区签到奖励日历** at the top of the page. The calendar shows the past seven Beijing dates, including results checked during the current session and `未检查` for unchecked dates. Each row names the day's reward amount and currency only after 米游社 confirms delivery; unchecked or unobserved days show `未知`, and failed days show `不可用` instead of a zero or an inferred reward. The task state carries no per-day reward history, so the launcher never backfills past dates from the current mission definition. If sign-in succeeds and delivery is still unconfirmed, use **检查奖励领取** next to today's result to refresh the reward status.

Use **重试社区签到** next to today's result after a failure. If 米游社 requires verification, complete verification or sign-in in the app, then retry. If the launcher asks you to scan again, use **重新扫码** next to the result to renew the same account. Older authorizations may need a fresh scan to supply the separately encrypted community sign-in session. See the [T11 sign-in validation](docs/validation/t11.md) and [T13 calendar validation](docs/validation/t13.md).

Below the community calendar, **原神游戏签到** signs in the verified Sky Island game UID through the game's own activity endpoint. It runs independently from community sign-in when the launcher opens, stays idempotent once the service reports the day as signed, and persists one record per `(account, UID, Beijing date)` in the local SQLite database. The section shows the target UID, today's status, today's reward name and amount, the month's signed day count, and the past seven Beijing dates, including `未检查` for unchecked dates. Rewards come from the activity definition's text fields; the launcher does not download reward icons. Removing the account hides the section, and switching accounts only shows records for the current account and UID.

## Windows launcher: existing official mainland-China installation

The Rust root discovers existing installations from the current-user and machine
uninstall registry entries (both registry views), legacy launcher `config.ini`
paths, and common Program Files locations. The home page shows the complete path
of a single candidate or lets you choose among multiple candidates. Click
**确认保存目录** to set the default and reveal **普通启动**. If automatic discovery
finds no candidates, use **选择已有游戏** to browse, or open **管理游戏** to choose
a new installation location and download in **游戏管理**.

**游戏管理** shows the current default directory. Use **更换目录** to find moved
installations with **重新查找**, browse with **选择游戏目录**, or enter a path and
click **使用此目录**. A valid game directory contains `YuanShen.exe`,
`YuanShen_Data`, and an official-channel `config.ini`. Choosing a legacy launcher
directory also resolves its game path. A failed save keeps the previous default.

The default is stored atomically in `%LOCALAPPDATA%/Genshin-Go/settings.json`.
The app validates it again on reopening and before **普通启动**. Ordinary launch
uses the Windows shell with the game directory as the working directory; Windows
may ask for elevation according to the game's manifest. **已请求启动游戏** means
Windows accepted the request. The game opens its login screen separately.

## Windows launcher: download and install

In **游戏管理**, choose **选择安装位置** to select the parent for a new `Genshin Impact Game`
directory, then click **开始下载**. The launcher downloads the current mainland-China
official release and the Chinese voice pack. The selected drive needs room for the
installed files (about 150 GB for version 7.2.0). Choose a writable parent without
an existing `Genshin Impact Game` directory.

Use **暂停下载** and **继续下载** to control the transfer. Closing the launcher keeps
the verified data. On reopening, click **继续下载** to resume the saved task. Once
the install finishes, the new game directory becomes the default for **普通启动**.
See the [T06 protocol and Windows validation record](docs/validation/t06.md).

## Windows launcher: verify and repair game files

In **游戏管理**, the **校验并修复游戏文件** card checks the default installation
against the checksum-verified official manifest for its recorded version:
files with a matching size are hashed, and the result separates **缺失**,
**大小不符**, and **内容不一致** with a per-file list. Use **开始校验** to scan
(read-only, so it may run while the game is open) and **暂停校验** /
**取消校验** to stop at a boundary. A scan whose installed version differs
from the official release reports the mismatch instead of marking the whole
installation damaged; update first, then verify again.

When problems are found, **修复 N 个问题文件** re-downloads only those files.
Replacements are staged beside the game directory and verified before any
game file changes; writing waits until the game has exited, runs under the
directory lock that also blocks launching, and backs up every replaced file
first. After rewriting, the full check runs again: only a clean recheck is
reported as complete, and any failure explicitly rolls back to the
pre-repair state (or says where the backups are) without marking completion.
Files outside the manifest are never touched. A clean scan says
**校验通过，全部完整，无需修复**.

If the installation lives in a protected directory such as
`C:\Program Files`, repair is refused before staging anything and the card says
**当前游戏目录需要管理员权限才能修复**. The selected files are saved, so
**以管理员身份重启启动器** hands the same task to the elevated instance, where
**继续修复** finishes exactly those files; **取消** clears the saved task
instead of leaving a dead end and **开始校验** stays available. Incremental
updates and preload downloads share the same prompt, restart, cancel, and
post-restart resume flow when their directory needs administrator rights.

The isolated interaction suite runs the same Rust launcher with a controlled
application environment. It never launches the real game or writes the user's
settings:

On Windows, run the local checks in PowerShell 7.2 or later:

```powershell
./scripts/check-windows.ps1
```

The script runs `check-static.ps1` (including `scripts/check-architecture.ps1`
C1–C8 guards, `scripts/check-seams.ps1` C9 seam/deletion guards,
`scripts/check-dead-code.ps1`, `nsh check` and
`./scripts/check-native-types.ps1 -Check`), Clippy, Rust unit tests including
Rust architecture guards, the offline ticket synchronization tests, and the NSH
checks and tests for both the root project and the interaction fixture.
`check-windows.ps1` also runs a dedicated serial hidden-`.windows` stage: every
root `.windows/*.test.tsx` and `tests/.fixture/.windows/*.test.tsx` file runs
separately with `nsh test <file> --target windows -j 1` under its own temporary
`GENSHIN_GO_DATA_DIR` and `APPDATA` (the seeded `playtime-dialog` and
`settings-clear-cache` files receive `seed_ui_fixture` data, and the root group
sets `NSH_APP_DIR` for `window-close`), then restores the environment and removes
temporary directories and leftover `_capture_ui_*` / `_capture_fixture_*` files.
The root `*.test.tsx` loop likewise gives every split root test file (App,
Settings, Encyclopedia, Profile, Achievements, Plugins, Wishes) its own isolated
data directory. It prints each stage's duration and a summary table at the end.
During development use `./scripts/check-windows.ps1 -Fast`, which runs only
Clippy and `cargo test --locked --lib` and prints the stages it skipped.
`-OnlyWindowsTests` runs only the hidden-`.windows` stage for targeted
verification. Use `./scripts/check-windows.ps1 -Changed` (optionally with `-BaseRef origin/main`) to
classify the diff against `origin/main` plus working-tree changes: documentation or
`scripts/` changes run static checks and offline script self-tests only; pure `ui/`
TS/TSX changes skip Rust Clippy/unit tests and run static checks plus NSH stages;
Rust, Cargo, bridge, fixture changes or unknown scope fall back to the full gate.
`-Changed -PlanOnly` prints the plan without building. Run the explicit full script
(without `-Changed`) once locally before merging; CI uses the same full command.
When `tests/.fixture/target/` does not exist and `CARGO_TARGET_DIR` is unset, the
fixture stage reuses the root `target/` compile cache; otherwise it keeps its own
target directory. By default (and with explicit `-ParallelNsh`, kept for compatibility)
the root NSH `check`/`test` stage and the isolated fixture NSH `check`/`test`
stage run concurrently in separate child processes, each with its own working
directory, environment, temporary `APPDATA` directory and log files; the script
replays both logs, checks both exit codes, and removes child processes, temporary
directories and the loopback HTTP fixture on both success and failure. Pass
`-SerialNsh` to force the strict serial path. `-Fast` skips all NSH stages so
parallel NSH options do not apply, and `-Filter` runs every root `*.test.tsx`
file individually with `--filter` (each with its own data directory) and never
parallelizes with the fixture or hidden-`.windows` stage.
Optional local tools degrade gracefully: `cargo-nextest`, `sccache` and `lld-link`
are detected and shown but never required; `-UseSccache` opts into an installed
`sccache` explicitly (absent tools make that flag fail with installation guidance),
while CI and machines without them run the unchanged default toolchain. The `nsh`
CLI on `PATH` must match the pinned workspace `nsh-*` dependency version
(`nsh 0.10.1`); `check-static.ps1` rejects a mismatched CLI such as `0.11.x`, so
install the pinned CLI instead of upgrading dependencies. Measurements
and rationale are in [docs/performance/check-windows.md](docs/performance/check-windows.md).
Windows CI runs the same script. The root tests use a fresh `GENSHIN_GO_DATA_DIR`
that the script removes after the run, point `GENSHIN_GO_PLUGIN_CATALOG` at
`tests/data/plugin-catalog.json` so the preset plugin repository stays offline
and reproducible, point `GENSHIN_GO_GAME_DATA` at `assets/game-data-v2.json`
so game data tables never hit GitHub during tests, and start a temporary
`127.0.0.1` loopback HTTP fixture that serves the encyclopedia pack sequence
(valid pack → corrupt pack → HTTP 504 timeout) and the app update sequence
(valid manifest + archive → corrupt manifest → HTTP 504 timeout → up-to-date).
`GENSHIN_GO_ENCYCLOPEDIA_URL` and `GENSHIN_GO_APP_UPDATE_URL` point at that
fixture, `GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH` and
`GENSHIN_GO_APP_UPDATE_AUTO_CHECK` are `off` so only the explicit update tests
perform checks, `GENSHIN_GO_IMAGE_CACHE_ORIGIN` is empty so image requests are
disabled and fall back to inline SVG placeholders,
`GENSHIN_GO_CAPTURE_FIXTURE` points at
`crates/core/src/capture/testdata/login_handshake.json` so the built-in packet
source replays fixture frames instead of starting the elevated pktmon helper,
and `GENSHIN_GO_APP_UPDATE_APPLY=noop` makes an install only stage a dry run.
Production code has no environment-variable update fixtures. NSH keeps its
normal CLI cache location; each NSH test stage (root and fixture) isolates
`APPDATA` to its own temporary directory so NSH runner logs and host data never
touch the real user profile, and removes that directory afterwards. Real
`pktmon`, UAC prompts and game logins remain manual validation steps. When running `nsh test` or `nsh test nsh.json` directly
against the Rust root, set `GENSHIN_GO_DATA_DIR` to an isolated absolute
directory, `GENSHIN_GO_PLUGIN_CATALOG` to the fixture catalog above,
`GENSHIN_GO_GAME_DATA` to the game data snapshot, `GENSHIN_GO_IMAGE_CACHE_ORIGIN`
to empty (disabled) or to a local loopback image origin when a test needs real
image responses, `GENSHIN_GO_CAPTURE_FIXTURE` to the capture fixture above,
and run the same temporary loopback HTTP fixture for
`GENSHIN_GO_ENCYCLOPEDIA_URL` and `GENSHIN_GO_APP_UPDATE_URL`;
also set `GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH=off`,
`GENSHIN_GO_APP_UPDATE_AUTO_CHECK=off` and `GENSHIN_GO_APP_UPDATE_APPLY=noop`.
The isolated fixture suite also runs the built-in capture decoder, so the
script points `GENSHIN_GO_GAME_DATA` and `GENSHIN_GO_ENCYCLOPEDIA` at the same
snapshots there; set them too when running `nsh test` from `tests/.fixture`
directly. The script now also gives the fixture its own temporary
`GENSHIN_GO_DATA_DIR`. NSH's headless test runner never enables desktop
self-elevation, so headless `nsh test` can never raise a Windows UAC prompt,
and the root `App` refuses to mount a debug build without an isolated data
directory.
The fixture replays
`crates/core/src/capture/testdata/recorded_inventory.json` instead of starting the elevated
helper. Its capture scenarios cover denied elevation, a listener that is never
ready or times out, a skipped or cancelled sync, a recorded session that ends
before all four categories arrive, partial categories, and launch coordination
with plugin injection.
Real-image and 90-character performance regressions (#318) use a loopback PNG
image server inside the isolated profile fixture and a shared 90-character,
four-snapshot inventory seed. See
[docs/performance/real-image-regression.md](docs/performance/real-image-regression.md)
for the Rust/TSX/real-window commands and screenshot entry.

From `tests/.fixture` (with isolated `GENSHIN_GO_DATA_DIR` and `APPDATA`), run
`nsh test .windows/tsx-account-dialogs.test.tsx --target windows` to verify the TSX
account removal and history deletion dialogs keep reading order, Tab trapping,
Enter/Escape default cancel and focus restoration in a real Windows window.
Run `nsh test .windows/tsx-profile-dialog.test.tsx --target windows` to verify the
TSX preset deletion dialog keeps the same keyboard focus contracts.
From the repository root (with an isolated `GENSHIN_GO_DATA_DIR` and `APPDATA`),
run `nsh test .windows/confirm-dialog.test.tsx --target windows` to verify the
shared TSX `ConfirmDialog` satisfies the five Windows keyboard focus contracts:
Escape and default-Enter cancel, the default focus lands on 「取消」, Tab reaches
the confirm button, two Tabs stay trapped back on 「取消」, and closing restores
focus to the trigger. Run `nsh test .windows/wishes-import-dialog.test.tsx --target windows` from the
repository root (with an isolated `GENSHIN_GO_DATA_DIR` and `APPDATA`) to verify
the UIGF ownership `ConfirmDialog` keeps Cancel as the default focus, cycles
its interactive record-group and target-UID children in both Tab directions,
activates them with Enter, cancels safely with Enter/Escape with focus restored
to the trigger, presents the primary confirm action, and completes a keyboard
import using `tests/data/uigf-v4.1-unknown-uid.json`.
With `GENSHIN_GO_PLUGIN_CATALOG` pointing at
`tests/data/plugin-catalog.json`, run
`nsh test .windows/plugins-dialogs.test.tsx --target windows` to verify the
Plugins page injection confirmation, plugin acquisition and plugin deletion
dialogs keep the same keyboard focus and safe Escape contracts. Seed the
isolated data directory with
`cargo run --locked -p genshin-go-workbench --example seed_ui_fixture -- <dir>`
before running `nsh test .windows/playtime-dialog.test.tsx --target windows` to
verify the same contracts on the TSX Game Management playtime clear dialog.
Run `nsh test .windows/topbar-controls.test.tsx --target windows` to verify the
48px hidden custom title bar keeps the theme toggle and sidebar toggle clear of
NSH's drawn Windows minimize/maximize/close caption buttons at `760×600`,
`1040×720` and the `1920×1280` default window in both color schemes, with both
controls remaining
independently clickable.
Run `nsh test .windows/window-close.test.tsx --target windows` from the
repository root with an isolated `GENSHIN_GO_DATA_DIR` and `APPDATA` plus
`NSH_APP_DIR` pointing at the repository root (so the app installs the same
standalone close lifecycle as `nsh run` and packaged builds) to verify the real
Windows close caption button hides the main window in close-to-tray mode and
exits the process in the default quit mode.
Run the [live account validation](docs/validation/t02.md#重跑验证) separately.

Windows storage tests create their own temporary databases and use DPAPI under
the current Windows user. If a sandboxed test reports `Windows 无法保护或解密凭据`,
rerun the same command from that user's PowerShell session with access to DPAPI.
To run the isolated storage tests alone, use
`cargo test --locked --lib local_db::tests::`.
For a read-only schema and UID space check, see the
[SQLite diagnostic commands](docs/validation/t04.md#sqlite-结构检查).

The fixture has its own NSH entry and must run from its directory. Its hidden
directory keeps the root runner from discovering tests for a different Rust root.
Both `.nsh/`
and `target/` remain generated directories. Windows launch validation steps are
recorded separately in `docs/validation/t01-windows-launch.js`; running them
requests a real game launch and changes the launcher's default directory.

The workspace is split into reusable layers: `crates/core` holds domain, storage, capture, and service code without NSH UI; `crates/workbench` holds pure Rust services and the `genshin-go/native` bridge modules (plus the `feature = "fixture"` offline simulation); `crates/agent` and `crates/proxy-protocol` are independent components; `apps/desktop` is the Windows desktop native-module entry. The formal UI entry is the root TSX shell `App.tsx`, a thin mount that forwards to `ui/App.tsx` (TSX sources under `ui/design`, `ui/shell`, `ui/encyclopedia`, `ui/account`, `ui/home`, `ui/game`, `ui/home-game`, `ui/plugins`, `ui/profile`, `ui/achievements`, `ui/inventory`, `ui/wishes` and `ui/profile`), gated on the `Ready` event from the native `BridgeHost` exported by `apps/desktop/src/lib.rs` through `#[native_module("genshin-go/native")]`.

```sh
nsh run                      # this machine's backend; --target ios, android, web, macos, linux or windows
nsh check                    # cargo check of the crate, then type checks TSX sources/tests
nsh test                     # headless root TSX tests; configure GENSHIN_GO_DATA_DIR first
nsh test nsh.json --trace    # mount trace; configure GENSHIN_GO_DATA_DIR first
nsh package --target web     # or ios, android, macos, linux, windows
```

`nsh run` launches the TSX entry (`App.tsx`) on QuickJS with the Rust crate's native exports on every platform; `nsh package` packages the same entry and its Rust host. A development build requires an explicit isolated `GENSHIN_GO_DATA_DIR` and refuses to start against the default `%LOCALAPPDATA%\Genshin-Go` directory. Use `./scripts/dev-launch.ps1` to build when needed and launch the current worktree build with a temporary isolated data directory (see [docs/dev-isolation.md](docs/dev-isolation.md)); the packaged app keeps the default user directory and per-data-directory single-instance behavior, while test commands (`nsh test`, `cargo test`) must first point `GENSHIN_GO_DATA_DIR` at an isolated directory as described above, so they never touch live data.

See [docs/dev-isolation.md](docs/dev-isolation.md) for the isolation design, worker launch rules, checklist, and shared
paths (the real game directory and game staging beside it).

The `nsh` commands build the app's runners from the NSH crates `Cargo.toml` depends on: crates.io's at the version of
the `nsh` you run (keep the `nsh-*` dependencies at that version when you upgrade `nsh`), or an NSH checkout's by path.

## TSX 应用入口与原生桥接

正式应用入口是根目录的 `App.tsx`（`nsh.json` 不再声明 Rust `"root"`），仅作为极薄转发挂载 `ui/App.tsx` 的 TSX 外壳：`BridgeHost` 先安装纯 Rust 服务与 `genshin-go/native` 桥接，通过 `Ready` 事件握手后再挂载 `AppShell`（48px 隐藏标题栏、主题/侧栏控制、账号卡片槽位、全局通知栏与按页导航）。TSX 源码统一收拢在 `ui/` 下：`ui/design/` 是按 [DESIGN.md](DESIGN.md) 收敛的共享设计系统（双主题语义色板、7 档字号、4px 网格、`<= 6px` 圆角、`stroke-width="2"` SVG 图标集与按钮/卡片/状态条/分段控件/开关/分页/表单行/`ConfirmDialog`/`ContentDialog` 原语；`ui/design/components.tsx` 为统一 barrel，单组件实现位于 `ui/design/components/`），`ui/shell/` 是应用外壳与设置页，`ui/wishes/` 是祈愿分析页（卡池总览、已垫与当次水位、虚拟化记录明细、UIGF 导入导出及资料跳转返回），共享原语的测试探针入口位于 `tests/.fixture/`，由 `scripts/check-static.ps1` 零豁免门禁校验。**游戏资料库**页在 `ui/encyclopedia/`（分类浏览、折叠筛选、跨类搜索、详情试算与返回栈），数据遍历与计算由 Rust 侧强类型 `EncyclopediaBridge`（`crates/workbench/src/encyclopedia/bridge.rs`，经 `genshin-go/native` 暴露）完成；其他页面可通过 `ui/encyclopedia/navigation.ts` 的 `openEncyclopediaDetail` / `EncyclopediaNavigationContext` 直达指定实体详情并返回来源页面。**账号管理**页在 `ui/account/AccountPage.tsx`（米游社扫码授权、账号检查与移除、UID 数据空间、社区签到与游戏签到日历），通过 `genshin-go/native` 的 `NativeAccount` 桥接共享 Rust 账号、UID 数据空间与签到服务。**首页**与**游戏管理**页在 `ui/home/` 与 `ui/game/`，通过强类型 `NativeHomeGame`（`crates/workbench/src/launcher/home_game_bridge.rs`，经 `genshin-go/native` 暴露）订阅游戏目录发现与确认、普通启动与内置抓包状态、下载安装/增量更新/预下载/校验修复任务、游玩时间统计与清空确认、每日签到摘要和圣遗物预设状态；页面切换或销毁时释放事件订阅。**祈愿分析**页在 `ui/wishes/`，统计、保底水位、筛选分页、记录投影与归档导入导出由 Rust 侧 `NativeWishes`（`crates/workbench/src/wishes/bridge.rs`）完成，不向 QuickJS 传递整包原始祈愿记录。**插件管理**页在 `ui/plugins/`（注入总开关与确认弹窗、内置游戏内代理独立开关、插件启停/删除、获取插件弹窗、动态配置表单），扫描、安装校验与配置读写由 Rust 侧 `NativePlugins` 桥接（`crates/workbench/src/plugins/bridge.rs`，经 `genshin-go/native` 暴露）承接并与 Rust 首页共享会话状态。**已拥有角色**页在 `ui/profile/`（持有名单、养成计划角色/武器子页签、圣遗物预设编辑与游戏内代理穿戴），通过 `NativeProfile`（`crates/workbench/src/profile_bridge.rs` 与 `crates/workbench/src/growth/bridge.rs`，经 `genshin-go/native` 暴露）完成角色/圣遗物名称与头像解析、养成材料筛选与库存缺口试算、预设绑定指纹校验和逐件穿戴回执，并复用 `ui/encyclopedia/navigation.ts` 的材料详情跳转与返回栈保留养成计划编辑态。全部 10 个工作台页面均已迁移至 TSX（`ui/` 下按页面分目录），`crates/workbench` 只承载纯 Rust 领域服务、桥接投影与 `feature = "fixture"` 的离线夹具注入；旧 Rust 页面面板、嵌入式 `Workbench` 与独立 `apps/desktop/src/main.rs` 入口均已移除。

根目录 `*.test.tsx`（`App`、`Settings`、`Encyclopedia`、`Profile`、`Achievements`、`Plugins`、`Wishes`）与 `nsh test` 现在针对 TSX 入口运行；`nsh check` 同时检查 Rust crate 与 TSX 类型。实时开发通过 `nsh run App.tsx`（隔离环境见下方 `dev-launch.ps1`）。架构文档、护栏清单与失败修复指引见 [docs/architecture/README.md](docs/architecture/README.md)。

NSH-generated files stay in `.nsh/`: runner sources in `.nsh/rust/` and default packages in `.nsh/out/`.
Cargo keeps its normal `target/` directory and respects your existing `CARGO_TARGET_DIR`.

## UI/UX 规范与视觉评审

桌面工作台的跨页视觉令牌与 UX 交互契约见 [DESIGN.md](DESIGN.md) 与 `ui/design/`（[tokens.ts](ui/design/tokens.ts)、[components.tsx](ui/design/components.tsx)），可通过 `./scripts/capture-ui.ps1 -Seeded -Page <page>` 一键导出 `1920×1280` 宽屏双主题截图对照。新页面/改版的设计方向探索、按需并排对比与真实截图视觉审计工作流见 [.agents/skills/ui-design-workflow/SKILL.md](.agents/skills/ui-design-workflow/SKILL.md)（规范与验收清单仍以 [DESIGN.md](DESIGN.md) 与 [nsh-design-guides](.agents/skills/nsh-design-guides/SKILL.md) 为准）。
