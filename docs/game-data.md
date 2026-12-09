# 游戏数据表分发

内置抓包把游戏内的物品、词条、角色与技能 ID 翻译为 GOOD 导出需要的名称、套装、稀有度与属性。映射表不依赖 `ggartifact.com` 等外部数据服务，而是按游戏版本生成一个紧凑子集，自托管在本仓库的 `game-data` GitHub 发布资产中。运行时的下载、缓存、校验与回退都在 `crates/core/src/capture/game_data.rs` 内完成。

## 文件与范围

- 仓库内快照：`assets/game-data.json`。编译时嵌入为首次离线启动的内置基线。
- GitHub 发布资产：`https://github.com/IannTao/genshin-go/releases/download/game-data/game-data.json`。版本更新后覆盖同一资产名。
- 运行时缓存：`<应用数据目录>/game-data.json`。缓存文件额外记录 `fetchedAt`，与发布文档分离。

子集只保留内置抓包实际使用的表：

| 表 | 内容 | 用途 |
| --- | --- | --- |
| `weapons` | 物品 ID → GOOD 键、名称、稀有度 | 武器导出与装备归属 |
| `artifacts` | 物品 ID → 套装 GOOD 键、套装名、部位、稀有度 | 圣遗物导出 |
| `affixes` | 词条 ID → GOOD 属性键、数值 | 圣遗物副词条聚合 |
| `characters` | 角色 ID → GOOD 键、名称 | 角色导出与装备归属 |
| `skills` | 技能 ID → `auto` / `skill` / `burst` | 天赋等级归类 |

不发布 OCR 映射、描述、故事、图标或其它与内置抓包无关的上游内容。

当前仓库快照的来源版本记录在 `assets/game-data.json` 的 `sourceRevision` 与 `generatedAt` 字段中；每次重新生成都会更新这两个字段。

## 生成流程

输入是上游 capture catalog。它由 stardb-exporter 的 `data/` 输入（游戏导出的 `*ExcelConfigData.json` 与 `TextMap*.json`）生成，结构包含 `mappings`（GOOD 键与本地化名称）和 `capture`（`weapon_map`、`artifact_map`、`affix_map`、`character_map`、`skill_type_map`）。投影脚本只读取这些表，不重新分发原始文件。

每个游戏版本：

```powershell
pwsh -NoProfile -File ./scripts/build-game-data.ps1 `
    -SourcePath .scratch/genshin-capture-catalog.json `
    -OutputPath assets/game-data.json `
    -GameVersion <游戏版本>
```

脚本会：

1. 把英文名称转成 GOOD 键，并核对上游 `mappings` 中的本地化名称。
2. 只保留有 GOOD 角色映射的正式角色；测试头像、NPC 身体等条目会被丢弃。
3. 低稀有度武器缺少 OCR 名称时，回退到 `assets/weapon-growth-zh-cn.json` 或上游英文名；缺少本地化套装名时保留英文名，并在生成时输出警告。
4. 检查五张表均非空、计数一致后，以 UTF-8 无 BOM 写出文档。

提交前运行 `cargo test --locked --lib capture::game_data`，其中 `bundled_document_passes_production_validation` 会校验仓库快照。

## 发布

```powershell
pwsh -NoProfile -File ./scripts/publish-game-data.ps1          # 预览校验与 SHA256
pwsh -NoProfile -File ./scripts/publish-game-data.ps1 -Apply   # 上传到 game-data 发布
```

发布脚本会重新检查格式、来源版本与各表最低条目数，然后创建或更新固定标签 `game-data` 的 `game-data.json` 资产。发布后可用 `gh release view game-data --repo IannTao/genshin-go --json assets` 回读确认。

## 运行时行为

内置抓包管线在普通启动准备阶段调用 `GameData::load`（本模块提供加载、缓存与告警接口；全链路接入属于父规格的启动编排任务）。加载优先级：

1. 设置 `GENSHIN_GO_GAME_DATA`（绝对路径或相对路径）时直接读取并校验该文件，供隔离测试与本地排查使用，不访问网络。
2. 本地缓存未过期（`fetchedAt` 距今小于 24 小时）时直接使用缓存，不重复下载。
3. 缓存过期或缺失时，从 `GENSHIN_GO_GAME_DATA_URL`（默认上面的 GitHub 发布资产）下载，校验通过后覆盖缓存。
4. 下载失败、离线或新数据校验失败时，继续使用上一份有效缓存，并以 `Loaded.warning` 返回可读原因。
5. 连缓存也不可用时，使用编译期内嵌的 `assets/game-data.json`，同样返回告警；普通启动不被阻断。

下载文档必须满足：

- `format == "genshin-go-game-data"`。
- `version == 1`，且 `sourceRevision` 与 `gameVersion` 非空。
- `counts` 中五类计数与目录实际条目数一致。
- 武器 ≥ 200、圣遗物 ≥ 3000、词条 ≥ 200、角色 ≥ 100、技能 ≥ 100。
- 每条映射的键、名称、稀有度、部位与词条数值格式有效。

任一条件失败时整份新数据被拒绝，旧缓存文件保持原字节不变。

## 缺失映射告警

解析管线通过 `GameData::resolver()` 查询映射。遇到表中不存在的 ID 时，查询返回 `None`，解析逻辑跳过该条目但继续处理其余数据；`Resolver::warnings()` 按类别汇总缺失 ID（每类最多列 10 个，重复 ID 只记一次），返回可直接展示的中文告警。管线应在本次同步结果中显示或记录这些告警，而不是静默丢弃。

## 测试接缝

- `GENSHIN_GO_GAME_DATA`：指向仓库内夹具或 `assets/game-data.json`，让根组件测试完全离线。
- `GENSHIN_GO_GAME_DATA_URL`：替换下载地址，用于本地 HTTP 夹具或调试镜像。
- `scripts/check-windows.ps1` 已注入 `GENSHIN_GO_GAME_DATA` 并在结束后还原。
