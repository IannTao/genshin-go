# 界面截图证据

## 第一批（Top 8 第 1–7 项）

- `home-light.png` / `home-dark.png`：首页（`nsh test --target windows` 真实 Windows 渲染）
- `settings-light.png` / `settings-dark.png`：系统设置 → 外观

## 第二批（Top 8 第 8 项，四个页面骨架）

- `roster-light-batch2.png` / `roster-dark-batch2.png` / `roster-narrow.png`
- `inventory-light-batch2.png` / `inventory-dark-batch2.png` / `inventory-narrow.png`
- `community-light-batch2.png` / `community-dark-batch2.png` / `community-narrow.png`
- `game-light-batch2.png` / `game-dark-batch2.png` / `game-narrow.png`

## 第二批 P2 修正

- `community-light-p2.png` / `community-dark-p2.png` / `community-narrow-p2.png`：米游社签到日历三列对齐
- `roster-light-p2.png` / `roster-dark-p2.png` / `roster-narrow-p2.png`：角色资料去除重复状态行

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

## 一键四态截图自检（`scripts/capture-ui.ps1`）

日常开发或评审界面改动时，无需手工编写临时 `.test.tsx`，直接运行：

```powershell
./scripts/capture-ui.ps1 -Page settings
# 或一次导出多个/全部页面：
./scripts/capture-ui.ps1 -Page home,plugins
./scripts/capture-ui.ps1 -Page all
```

脚本会在隔离临时 `GENSHIN_GO_DATA_DIR` 与离线夹具下自动拉起 Windows 真机渲染窗口，按页输出 `light-wide`、`dark-wide`、`dark-narrow`、`light-narrow` 四态截图至 `.scratch/ui-review/<page>/`（已 gitignore），并在结束后清理临时测试脚本。
