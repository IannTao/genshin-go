# 界面截图证据

- `home-light.png` / `home-dark.png`：首页（`nsh test --target windows` 真实 Windows 渲染）
- `settings-light.png` / `settings-dark.png`：系统设置 → 外观

生成方式：在仓库根目录创建一个临时 `StyleShots.test.tsx`，用 `open(".", { width: 1040, height: 720 })` 打开真实工作台，
依次点击 `launcher-theme-toggle` 与 `nav-settings` 后调用 `app.screenshot(...)`，命令为
`nsh test StyleShots.test.tsx --target windows --foreground`（`GENSHIN_GO_DATA_DIR` 指向临时目录）。
截图对应第一批样式改造（Top 8 第 1–7 项），commit 见主分支提交记录。
