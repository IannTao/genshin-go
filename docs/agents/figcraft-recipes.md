# FigCraft MCP 操作与核验速查

阶段 3 使用 `figcraft` MCP 编辑 [docs/genshin-go.fig](../genshin-go.fig) 前按需查阅。

## 参数与命令速查

- **懒加载工具参数**：
  - `run_command`：传 `command` 与 `params`。
  - `export`：传 `ids` 与 `path`；导出前先确保目标目录已创建，避免 `os error 3`。
  - `save_file`：显式传入完整 `path`（如 `C:\Users\tyc\code\Genshin-Go\docs\genshin-go.fig`）。
- **常用命令约束**：
  - 批量创建与改写多变体画板优先使用 `edit.duplicate`（带 `map: true` 直接取映射 ID）+ `node.set`，单次 `batch` 控制在 1–2 张画板（≤40 条命令）以内。
  - `node.create` 的视觉样式（`fill`、`stroke`、`cornerRadius`、字体等）必须嵌套在 `props` 中；纯布局容器显式传 `props: { fill: "none" }`（默认 `#FFFFFF`）；含子弹窗的模态遮罩层保持 `opacity: 1` 并用 `"#RRGGBBAA"`（如 `"#00000073"`）设置半透明背景。
  - 删除节点使用 `edit.delete`（非 `node.delete`）。
  - 向自动布局容器插入新子节点后，按需调用 `node.reorder` 调整顺序。
  - `save_file` 或重新打开 `.fig` 后节点 ID 可能变化，先用 `page.list` / `node.find` 重新获取，不缓存保存前的 ID。

## 上下文与工具经济性

- 定位目标节点优先使用 `node.find` 与 `node.get`（指定 `fields`），避免对整张画板执行深层 `get_node` 将大量矢量顶点 JSON 灌入上下文。
- Windows 环境需脚本汇总大段导出的 JSON 时直接使用 `node -e`（避免调用受限的 Windows Store `python.exe` 别名）。

## 交付前齐套与零残留自检

- **全变体齐套**：调整页面结构、页签或删减功能时，同步更新该页全部外观变体（浅色/深色 × 展开/仅图标）并核对画板矩阵完整。
- **零残留检索**：对本次移除的功能词、旧入口词与内部实现术语运行 `node.find`，确认目标页面工作区内命中为 `0`。
- **玩家语言与视觉核验**：界面文案面向普通玩家，只陈述玩家可感知的状态与操作（内部键、ID、缓存/懒加载策略留给 ADR 与规格）；导出所有关键改动画板 PNG 并用 `read_file` 逐张核查对齐、截断与对比度后再保存提交。
