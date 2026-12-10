# 应用图标

Genshin-Go 桌面应用图标的源图与导出物。设计规范见 [DESIGN.md](../../../DESIGN.md)「应用图标」一节；本文件只记录文件构成、处理方式与重新导出方法。

## 来源

- **选定版本**：`agy-final-1`（老板于 2026-12-10 选定），由 agy 生成。
- **设计内容**：紫蓝渐变圆角底 + 金色星环 + 白发蓝眼吉祥物。源图未做任何重绘，不裁剪星环。

## 文件构成

| 文件 | 说明 |
|---|---|
| `app-icon-source.png` | 源图归档，1024×1024、不透明：紫色圆角底居中于深色展示背景中。字节与原始生成文件一致（SHA-256 `9D3189C0…F392E9055`），是唯一权威设计源。 |
| `app-icon-master.png` | 处理后母版，683×683：紧裁紫色圆角底至方框，圆角外透明。 |
| `app-icon.ico` | Windows 图标，内含 16 / 24 / 32 / 48 / 64 / 128 / 256 七档（PNG 压缩条目，256 档尺寸字节为 0）。 |
| `app-icon-16.png` … `app-icon-256.png` | 与 ico 同尺寸的 PNG，便于预览与引用。 |
| `export-icons.ps1` | 全自动导出脚本（PowerShell 7.2+、`System.Drawing`，无新增依赖）。 |

## 处理方式（导出时做，勿手工改导出物）

源图是带深色展示背景的整图，直接用作图标会让圆角出现黑角、且图标只占画面约 2/3。导出脚本因此只做背景处理，不动设计内容：

1. 沿瓷砖边界紧裁为方框（源图取证：瓷砖约在 170–853px 处）。
2. 从方框四角洪泛填充与展示背景同色的连通区域并置透明；瓷砖轮廓（无论何种圆角曲线）即洪泛边界，金环内的深色装饰不连通、不受影响。
3. 边缘 1–2px 抗锯齿像素按覆盖率去混色（还原瓷砖本色），覆盖率过低者不强行反混以免放大噪点。
4. 透明像素做前景色外延填充：GDI+ 缩放不做预乘混合时，可避免把深色背景色拖入边缘形成描边。
5. 高质量双三次缩放到 ico 各档尺寸；ico 条目直接嵌入同尺寸 PNG（Vista 起的标准做法）。

`app-icon-master.png`、`app-icon.ico` 与各尺寸 PNG 都是脚本产物：要改设计，替换 `app-icon-source.png` 后重新导出，不要手改它们。

## 重新导出

在仓库根目录执行（默认读同目录的 `app-icon-source.png`，可用 `-Source` 指定其他源图）：

```powershell
./docs/design/icons/export-icons.ps1
```

脚本会打印瓷砖取证框（left/top/side）并覆盖写回本目录全部导出物。需要 Windows 与 PowerShell 7.2 或更高版本（`System.Drawing` 仅 Windows 可用）。

## 接入点

- **打包 exe 图标**：`nsh.json` 的 `"icon"` 指向 `app-icon-master.png`；`nsh package --target windows` 据此生成包内 `nsh\icon.ico` 并把图标嵌入启动器 exe。
- **开发构建窗口/任务栏图标**：`apps/desktop/src/main.rs` 的 `AppOptions.icon` 指向本目录的 `app-icon.ico`（按可执行文件与工作目录向上查找工作区根目录），覆盖 `cargo run` 直接编译运行的场景；打包后的 runner 走上一项，不依赖此路径。
