# Genshin-Go 设计规范

页面与交互状态以设计稿 [docs/genshin-go.fig](docs/genshin-go.fig) 为权威；本文件记录设计稿之外的跨页面约定。

## 应用图标

- **使用版本**：`agy-final-1`，老板于 2026-12-10 选定（agy 生成）。设计为紫蓝渐变圆角底 + 金色星环 + 白发蓝眼吉祥物，不重绘、不裁剪星环。
- **权威源**：`docs/design/icons/app-icon-source.png` 是唯一权威设计源图（1024×1024 原图归档）；`docs/design/icons/app-icon-master.png`（683×683）是处理后母版；`docs/design/icons/app-icon.ico` 与 `app-icon-16.png`、`app-icon-24.png`、`app-icon-32.png`、`app-icon-48.png`、`app-icon-64.png`、`app-icon-128.png`、`app-icon-256.png` 是导出物，禁止手工编辑，改设计替换源图后重新导出。文件构成、处理方式与导出命令见 [docs/design/icons/README.md](docs/design/icons/README.md)。
- **导出规则**：紧裁紫色圆角底至方框（不裁星环）；圆角外必须透明，不得带深色展示底或白底（避免黑角/白角）；边缘去混色并外延透明区前景色，缩放后不得有深色描边；ico 至少含 16 / 24 / 32 / 48 / 64 / 128 / 256。全部由 `docs/design/icons/export-icons.ps1` 从源图自动生成。
- **接入位置**：打包 exe 图标走 `nsh.json` 的 `"icon"`（指向 `app-icon-master.png`）；`cargo run` 开发构建的窗口/任务栏图标走 `apps/desktop/src/main.rs` 的 `AppOptions.icon`（指向 `app-icon.ico`）。
- **换图标同步清单**：替换 `app-icon-source.png` → 运行 `export-icons.ps1` → 确认 `nsh.json` 的 `"icon"` 仍指向母版（路径变化时同步修改；`main.rs` 按工作区布局查找 ico，仅当 ico 路径变化时同步）→ 重新打包并确认产物 exe 带图标（PowerShell `[System.Drawing.Icon]::ExtractAssociatedIcon`）→ 更新本节与 `docs/design/icons/README.md` 的版本与日期。
