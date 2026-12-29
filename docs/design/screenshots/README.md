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
./scripts/capture-ui.ps1 -Page all
```

脚本会在隔离临时 `GENSHIN_GO_DATA_DIR` 与离线夹具下自动拉起 Windows 真机渲染窗口，按页输出默认 `1920×1280` 宽屏的 `light`、`dark` 双主题两张截图（`<page>-light.png`、`<page>-dark.png`）至 `.scratch/ui-review/<page>/`（已 gitignore），并校验截图比例、纯黑帧、页面限宽/居中与浅/深主题亮度关系，结束后清理临时测试脚本。此前批次的 `1040×720` / `760×600` 历史截图仅作存档，不再是截图审查基线。

## 黄金截图基线（`tests/screenshots/golden/`）

已迁移筛选工具栏或纳入收尾回归的页面将 1920×1280 浅/深截图基线提交到 `tests/screenshots/golden/<page>/<page>-<light|dark>.png`（当前：`achievements/`、`encyclopedia/`、`wishes/`、`profile/`、`game/`、`account/`、`plugins/`、`settings/`，由固定 `seed_ui_fixture` 数据生成）。运行：

```powershell
# 自动枚举 tests/screenshots/golden/ 下所有成对基线目录（当前为 achievements、encyclopedia、wishes、profile、game、account、plugins、settings）：
./scripts/check-ui-golden.ps1
# 仅检查指定页面（逗号或空格分隔，all 等同全部基线目录）：
./scripts/check-ui-golden.ps1 -Page achievements
./scripts/check-ui-golden.ps1 -Page achievements,inventory
# 重新生成基线（仅在有意变更设计后）：
./scripts/check-ui-golden.ps1 -UpdateBaseline -Page achievements
```

封装脚本自动枚举基线根目录下包含成对 `<page>-light.png` / `<page>-dark.png` 的子目录；缺半对基线或 `-Page` 指定的页面没有基线时会直接报错。默认对枚举出的全部页面调用 `scripts/capture-ui.ps1 -Seeded -Page <pages> -CompareBaseline`，对全图像素做带容差对比（默认单通道容差 8、最大差异比例 0.1%），支持 `-MaskRegion "x,y,w,h"` 屏蔽动态区域；差异超阈值时列出差异像素数、比例与包围盒并失败。`scripts/capture-ui.ps1` 的 `$goldenMasks` 为 `game` 基线固定屏蔽 `seed_ui_fixture` 临时目录 GUID、宿主可用磁盘空间、7 日图表日期与会话表时钟文本区域，筛选/清空控件与卡片几何仍参与像素对比。后续 Batch 1-5 只需提交新的 `tests/screenshots/golden/<page>/` 基线目录（并用 `-UpdateBaseline -Page <page>` 生成），无需修改入口脚本。完整审计与逐页批次见 `docs/design/filter-toolbar-audit.md`。
