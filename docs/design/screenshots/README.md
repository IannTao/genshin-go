# 界面截图证据

## 第一批（Top 8 第 1–7 项）

- `home-light.png` / `home-dark.png`：首页（`nsh test --target windows` 真实 Windows 渲染）
- `settings-light.png` / `settings-dark.png`：系统设置 → 外观

## 第二批（Top 8 第 8 项，四个页面骨架）

八个宽窗 `*-batch2.png`（浅色 / 深色）与六个 P2 修正 `*-p2.png`（米游社签到日历三列对齐、
已拥有角色去除重复状态行）已在 #202 中删除以缩小仓库；需要取证时从 git 历史取回。
同批窄窗截图保留：

- `roster-narrow.png`
- `inventory-narrow.png`
- `community-narrow.png`
- `game-narrow.png`

生成方式：在仓库根目录创建一个临时 TSX 测试，用 `open(".", { width: 1040, height: 1000 })` 打开真实工作台，
依次点击侧栏四个导航项，在浅色 / 深色下截图，再用 `setViewport(760, 600)` 截窄窗；
命令为 `nsh test Style2Shots.test.tsx --target windows --foreground`
（`GENSHIN_GO_DATA_DIR` 指向预先写入角色、背包与账号的临时目录）。
第一批同法生成，尺寸为 `1040×720`。

## 第三批（#55 背包快照浏览与 GOOD 导入）

- `inventory-55-light.png`：真实 UID 249917230 的最新内置抓包快照，浅色 `1240×1000`
- `inventory-55-light-import.png`：载入真实 GOOD v3 备份后的 UID、采集时间、时区与覆盖类别核对
- `inventory-55-dark.png`：同一导入核对状态，深色
- `inventory-55-narrow.png`：同一状态，窄窗 `760×600`

生成命令：临时 TSX 测试用 `nsh test InventoryShots.test.tsx --target windows`，
`GENSHIN_GO_DATA_DIR` 指向从本机真实应用数据复制的隔离目录（活动 UID 249917230），
通过 `app.screenshot(path)` 输出。

## 一键宽屏双主题截图自检（`scripts/capture-ui.ps1`）

日常开发或评审界面改动时，无需手工编写临时 `.test.tsx`，直接运行：

```powershell
./scripts/capture-ui.ps1 -Page settings
# 或一次导出多个/全部页面：
./scripts/capture-ui.ps1 -Page home,plugins
# 有数据（隔离 seed_ui_fixture 临时数据目录）宽屏双主题 + 状态矩阵：
./scripts/capture-ui.ps1 -Seeded -Page all
# 仅导出默认整页截图（黄金校验/快速目视）：
./scripts/capture-ui.ps1 -Seeded -Page all -State default
# 只导出某个关键状态（输出 <page>/<page>-<state>-<light|dark>.png）：
./scripts/capture-ui.ps1 -Seeded -Page achievements -State achievements-filter-active
```

脚本会在隔离临时 `GENSHIN_GO_DATA_DIR`、隔离 `APPDATA` 与离线夹具下自动拉起 Windows 真机渲染窗口，按页输出默认 `1920×1280` 宽屏的 `light`、`dark` 双主题两张截图（`<page>-light.png`、`<page>-dark.png`）至 `.scratch/ui-review/<page>/`（已 gitignore），并校验截图比例、纯黑帧、页面限宽/居中与浅/深主题亮度关系，结束后清理临时测试脚本与数据。此前批次的 `1040×720` / `760×600` 历史截图仅作存档，不再是截图审查基线。

### 参数与 `-State` 状态清单

- `-Page`：`home`、`game`、`account`、`profile`、`wishes`、`inventory`、`achievements`、`encyclopedia`、`plugins`、`settings`，或 `all`；支持逗号分隔/多次传入，也支持 `playtime`/`community` 别名。
- `-State`：`default`（只拍每页默认整页）、`all`（默认整页 + 下表全部状态）、或逗号分隔/多次传入的状态 ID（只拍指定状态；状态截图需要 `-Seeded`）。省略时 `-Seeded` 等同 `all`，因此 `capture-ui.ps1 -Seeded -Page all` 仍保留原有默认路径/命名，并额外产出所有状态截图；不带 `-Seeded` 时省略 `-State` 等同 `default`，保持原有单页/多页宽屏截图用法。状态图独立命名为 `<page>/<page>-<state>-<light|dark>.png`。`check-ui-golden.ps1` 内部使用 `-State default -Seeded`，只比对默认整页基线。
- 其他参数：`-OutDir`、`-Width`/`-Height`（默认 `1920×1280`）、`-BaselineRoot`、`-CompareBaseline`/`-UpdateBaseline`、`-MaxDiffRatio`、`-PixelTolerance`、`-MaskRegion`、`-Exact`、`-Foreground`、`-ReplayImages`、`-ImageReplayDir`。

| 页面 | 默认整页 | 自动状态 ID（`-State` 可用） | 说明 |
|---|---|---|---|
| `home` | `home-light/dark.png` | `home-narrow`、`home-risk-degraded`、`home-notification-sync` | 760×600 窄窗关键布局；#323 风控降级保留缓存（fixture 隔离数据）；通知中心打开 + 内置抓包同步 chip 浮层（fixture 隔离数据） |
| `game` | `game-light/dark.png` | `game-verify-filter-active`、`game-session-filter-week`、`game-session-filter-cross` | 校验问题 chips 选中态与内嵌计数（fixture 三类问题）；游玩会话近 7 天/跨日筛选激活态（seed 数据） |
| `account` | `account-light/dark.png` | `account-create-form` | 展开「新建本地 UID」InlineField 表单并显示 36px 输入、新建按钮与校验错误行 |
| `profile` | `profile-light/dark.png` | 既有附加态：`profile-detail`、`profile-growth`、`profile-growth-craft`、`profile-growth-editor`、`profile-planner-wear`、`profile-planner-targets`、`profile-planner-optimize`、`profile-planner-resource`、`profile-planner-farm`（浅/深） | 角色详情/养成/配装/资源规划状态 |
| `wishes` | `wishes-light/dark.png` | — | 默认祈愿分析整页 |
| `inventory` | `inventory-light/dark.png` | `inventory-materials`、`inventory-filter-active`；既有附加态：`inventory-artifacts`、`inventory-triage`、`inventory-filters`、`inventory-enhance`、`inventory-set-popover`、`inventory-table`、`inventory-export-dialog`、`inventory-compare`（浅/深） | 材料 tab + 按数量排序；武器筛选激活态（双手剑 + 已锁定 + ghost 重置） |
| `achievements` | `achievements-light/dark.png` | `achievements-filter-active`、`achievements-empty` | 仅委托任务激活态（含重置按钮）；空匹配态与清空筛选 |
| `encyclopedia` | `encyclopedia-light/dark.png` | 既有附加态：`encyclopedia-characters`、`encyclopedia-weapons-ascension`、`encyclopedia-set-popover`、`encyclopedia-artifacts-detail`、`encyclopedia-artifacts-table`、`encyclopedia-materials-purpose`、`encyclopedia-owned-furina`、`encyclopedia-owned-filter`、`encyclopedia-traveler-constellations`、`encyclopedia-expanded`、`encyclopedia-source-popover`、`encyclopedia-reset-dialog`、`encyclopedia-achievements-completed`、`encyclopedia-search-empty`、`encyclopedia-deeplink-origin`（浅/深） | 资料库筛选/弹层/空态/跨页深链返回 |
| `plugins` | `plugins-light/dark.png` | 既有附加态：`plugins-proxy-info`、`plugins-load-log`、`plugins-filter-attention`、`plugins-filter-empty`、`plugins-acquire-catalog`、`plugins-acquire-url-confirm`、`plugins-disable-agent-confirm`、`plugins-delete-confirm`（浅/深） | 插件状态筛选/弹层/确认态 |
| `settings` | `settings-light/dark.png` | — | 默认系统设置整页 |

`home` 的 `home-risk-degraded` / `home-notification-sync` 与 `game-verify-filter-active` 由 `tests/.fixture/CaptureFixtureApp.tsx` + `tests/.fixture/capture-states.ts` 驱动 FixtureHost 的隔离控制，截图前折叠夹具控制面板，输出仍为完整窗口尺寸；其他新状态与默认页由生产 TSX 入口 + `seed_ui_fixture` 隔离数据驱动。所有截图捕获使用 NSH 手动时钟冻结 JS 时间（`2026-12-29 12:34:56`）并关闭应用自动更新检查，避免通知中心时间戳/异步更新回执造成跨页漂移；`home-risk-degraded` 的缓存快照分钟文本由 Rust fixture 生成，仅作状态目视证据，不参与黄金基线像素对比。

## 黄金截图基线（`tests/screenshots/golden/`）

已迁移筛选工具栏或纳入收尾回归的页面将 1920×1280 浅/深截图基线提交到 `tests/screenshots/golden/<page>/<page>-<light|dark>.png`（当前 9 页：`account/`、`achievements/`、`encyclopedia/`、`game/`、`inventory/`、`plugins/`、`profile/`、`settings/`、`wishes/`，由固定 `seed_ui_fixture` 数据生成）。运行：

```powershell
# 自动枚举 tests/screenshots/golden/ 下所有成对基线目录（当前 9 页）：
./scripts/check-ui-golden.ps1
# 仅检查指定页面（逗号或空格分隔，all 等同全部基线目录）：
./scripts/check-ui-golden.ps1 -Page achievements
./scripts/check-ui-golden.ps1 -Page achievements,inventory
# 要求每页精确 diff 0（默认容差仍保留作安全网）：
./scripts/check-ui-golden.ps1 -Exact
# 重新生成基线（仅在有意变更设计或确定性状态修正后）：
./scripts/check-ui-golden.ps1 -UpdateBaseline -Page achievements
```

封装脚本自动枚举基线根目录下包含成对 `<page>-light.png` / `<page>-dark.png` 的子目录；缺半对基线或 `-Page` 指定的页面没有基线时会直接报错。默认对枚举出的全部页面调用 `scripts/capture-ui.ps1 -Seeded -Page <pages> -State default -CompareBaseline`，对全图像素做带容差对比（默认单通道容差 8、最大差异比例 `0.1%` 作安全网，当前 9 页单页与多页模式均精确 diff 0；`-Exact` 会把任何非零像素差异判失败），支持 `-MaskRegion "x,y,w,h"` 屏蔽动态区域；差异超阈值时列出差异像素数、比例与包围盒并失败。`scripts/capture-ui.ps1` 的 `$goldenMasks` 为 `game` 基线固定屏蔽 `seed_ui_fixture` 临时目录 GUID、宿主可用磁盘空间、7 日图表日期与会话表时钟文本区域，筛选/清空控件与卡片几何仍参与像素对比。默认截图状态固定：所有捕获使用 NSH 手动时钟冻结 JS 时间并关闭自动更新检查，成就页等待全部合辑图标加载，避免异步回执/时间戳/占位图竞态导致跨页漂移。后续 Batch 1-5 只需提交新的 `tests/screenshots/golden/<page>/` 基线目录（并用 `-UpdateBaseline -Page <page>` 生成），无需修改入口脚本。完整审计与逐页批次见 `docs/design/filter-toolbar-audit.md`。

## 真实官方图片回放（`-ReplayImages` / `-ImageReplayDir`）

默认模式完全离线：回环图片服务只返回内置占位 PNG，不访问网络，黄金基线与默认 `capture-ui` 输出保持不变。需要目视确认真实角色立绘/头像/武器/材料图标时使用可选回放：

```powershell
# 按需联网下载官方图片并缓存到临时目录，再截真实立绘（仅显式传 -ReplayImages 才联网）：
./scripts/capture-ui.ps1 -Seeded -Page profile -ReplayImages -OutDir C:\Users\tyc\AppData\Local\Temp\opencode\ui-verify-retro-profile-real
# 之后可完全离线复用缓存目录（或手动准备镜像目录）：
./scripts/capture-ui.ps1 -Seeded -Page profile -ImageReplayDir C:\Users\tyc\AppData\Local\Temp\opencode\genshin-go-image-replay
```

- 默认缓存在 `%TEMP%\genshin-go-image-replay`，目录按官方 URL 解码路径镜像，例如 `<dir>/hoyowiki/picture/character/神里绫华/avatar.png`（抽卡立绘）与 `<dir>/game_record/genshin/character_icon/UI_AvatarIcon_Ayaka.png`；也可用 `-ImageReplayDir <dir>` 指定自己的离线目录。
- `-ReplayImages` 仅对缺失的受信官方图片按需发起 HTTPS 下载：路径映射来自 `assets/official-icon-overrides.json` 与官方 CDN 规则（`upload-os-bbs.mihoyo.com`、`bbs.hoyolab.com`、`upload-static.hoyoverse.com` 等），只读下载并写入本地缓存，不携带/上传任何用户数据，不触碰真实数据目录，应用侧仍只连接 `GENSHIN_GO_IMAGE_CACHE_ORIGIN` 的本地回环地址。下载失败或未命中时回退默认占位 PNG，不阻塞截图。
- 仅 `-ImageReplayDir` 不联网，只读取目录内已有文件；`-ReplayImages` 与 `-CompareBaseline` / `-UpdateBaseline` 互斥（黄金基线必须使用离线占位图）。`profile-detail-light/dark.png` 可用于确认真实抽卡立绘槽位，`profile-light/dark.png` 等用于确认真实头像/图标。

## UI 票提交 UIUX 证据要求

- 改动涉及外观的 UI 票需提供对应页面的默认 `1920×1280` 浅/深双主题截图（`capture-ui.ps1 -Seeded -Page <page>` 或 `-Page all`），并附本次改动涉及的关键状态截图（如筛选激活、空态、弹层、降级/窄窗态；使用 `-State <id>` 定向导出）。若某类状态不适用或未截图，需在交接中说明原因或指出已由哪条契约测试覆盖。
- 目视评审默认使用离线占位图确认布局/层级/对比；涉及真实角色立绘或图标观感的改动再加跑 `-ReplayImages` 并保留截图目录。提交证据时请列出输出目录、状态清单与门禁结果（`check-static.ps1`、`check-ui-golden.ps1`、`capture-ui.ps1 -Seeded -Page all`）。
