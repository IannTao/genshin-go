# Issue #55 验收记录：浏览背包快照并用材料库存计算养成缺口

## 真实数据

- 真实内置抓包快照：本机 `%LOCALAPPDATA%\Genshin-Go\launcher.sqlite3` 复制到隔离目录，活动 UID `249917230`。
  最新快照 `2026-12-06T16:22:11.871Z`，来源 `Genshin-Go`，GOOD v3，覆盖武器、圣遗物、材料；
  286 件武器、2,503 件圣遗物、1,504 种材料。
- 真实 GOOD v3 文件：`C:\Users\tyc\Downloads\Programs\genshin_export_2026-11-22_16-25-43.json`，
  来源 `yas-GOODScanner`，无 `metadata.uid` / `metadata.capturedAt`，采集时间由原始文件名预填为
  `2026-11-22T16:25:43`，界面要求补全时区后以 `+08:00` 预览与确认。
- 真实应用备份：`C:\Users\tyc\AppData\Local\Genshin-Go\inventory-backups\249917230-1A6104D5-5C33-4C68-B1E8-EAC1B67CFDD5.json`，
  用于界面核对 UID、采集时间、时区与覆盖类别。

## 实机导入结果

在隔离数据目录中按界面流程载入 GGScanner 文件：

1. 读取后显示来源 `yas-GOODScanner · GOOD v3`、覆盖类别「武器、圣遗物」，并提示文件未提供材料。
2. 补全 `2026-11-22T16:25:43+08:00` 后预览：`UID 249917230 · 武器 253 件 · 圣遗物 2528 件`，
   判定为历史快照，目标 UID 最新相关快照为 `2026-12-06T16:22:11.871Z`。
3. 确认导入后数据库新增快照：
   `id=18, captured_at=2026-11-22T16:25:43+08:00, source=yas-GOODScanner, coverage=3, weapons=253, artifacts=2528`。
4. 导入前备份写入隔离目录 `inventory-backups`，文件 1,055,853 字节；原最新快照仍保留，武器与圣遗物按类别回看。

## 米游社材料同步

- 授权门禁、材料快照、同步前备份与武器/圣遗物保留由受控 `MiyoushePort` 集成测试覆盖：
  浏览 UID 与授权 UID 不一致时不出现同步按钮；一致时同步写入仅含材料的快照并保留原装备快照。
- 用本机真实授权 UID `249917230` 在隔离目录实测线上养成计算器：界面正确进入「正在从米游社同步材料…」，
  约 30 秒后显示「米游社养成计算器超时，请重试」。本环境未能完成线上返回，因此不把第 5 条勾为已验收。

## 界面截图

- `docs/design/screenshots/inventory-55-light.png`：真实最新快照，浅色 1240×1000。
- `docs/design/screenshots/inventory-55-light-import.png`：真实 GOOD 备份的 UID、采集时间、时区、覆盖类别核对。
- `docs/design/screenshots/inventory-55-dark.png`：同一状态深色。
- `docs/design/screenshots/inventory-55-narrow.png`：同一状态窄窗 760×600。

生成命令：隔离数据目录下运行临时 `nsh test InventoryShots.test.tsx --target windows`，
截图由 `app.screenshot(path)` 从真实 Windows 渲染输出。

## UI 审查（P0–P3）

- P0：0。未新增纯黑、`theme()`、超过 6px 圆角、装饰彩色或裸色值；输入框、卡片、分段控件沿用现有语义令牌。
- P1：0 个未处理项。真实快照中空装备归属显示为「未装备」；导入/同步入口置于页面顶部，打开后表单紧邻入口；
  搜索与排序使用现有分段控件，窄窗自动换行。
- P2：保留「原始采集时间」独立行，与顶部状态条的时间信息重复，但便于历史快照核对；后续可合并。
- P3：快照历史按钮未显示快照总数，可选优化。

## 自动化覆盖

- `cargo test -p genshin-go-core --lib inventory`：GOOD v1–v3 解析、UID/时间冲突、`gi_off`、材料重复、
  Inventory Kamera 空类别、导入前备份、按类别保留装备、UID 隔离、显式空材料快照、米游社授权复核。
- `cargo test -p genshin-go-workbench --lib inventory`：浏览/搜索/排序/GOOD 导入/取消/历史/UID 隔离、
  导入材料驱动养成缺口与采集时间、米游社同步仅限匹配 UID 且保留武器与圣遗物。
- `cargo test -p genshin-go-workbench --lib growth::tests`：材料库存扣减后的经验缺口。
- 根组件测试仍覆盖背包页在窗口变窄时的重排与侧栏导航。
