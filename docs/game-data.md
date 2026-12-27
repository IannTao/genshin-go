# 游戏数据表分发

内置抓包把游戏内的物品、词条、角色与技能 ID 翻译为 GOOD 导出需要的名称、套装、稀有度与属性。当前运行时只读取版本化 `game-data-v2` 文档：它由 `genshin-data-gen pack` 从已验证的三源数据仓库生成，采用 `genshin-data::container` 的紧凑 JSON、末尾 SHA-256 与 raw deflate 布局，并自托管在本仓库的 `game-data` GitHub 发布资产中。运行时的下载、缓存、校验与回退都在 `crates/core/src/capture/game_data.rs` 内完成。

## 文档格式

| 项 | 值 |
| --- | --- |
| `format` | `genshin-go-game-data` |
| `version` | `2` |
| 明文文件 | `assets/game-data-v2.json` |
| 压缩基线 | `assets/game-data-v2.json.deflate`（raw deflate，逐字节解压等于明文） |
| 校验 | 文档最后一组字节为 `,"checksum":"<64 位小写十六进制 SHA-256>"}` |

版本 2 携带七张强类型映射表：

| 表 | 内容 | 用途 |
| --- | --- | --- |
| `characters` | 角色 ID → GOOD 键、简中名称 | 已拥有角色导出、装备归属 |
| `skills` | 技能 ID → `auto` / `skill` / `burst` | 天赋等级归类 |
| `weapons` | 物品 ID → GOOD 键、名称、稀有度 | 武器导出 |
| `artifacts` | 物品 ID → 套装 GOOD 键、套装名、部位、稀有度 | 圣遗物单件导出 |
| `mainProps` | 圣遗物主词条属性 ID → GOOD 属性键 | 主词条翻译，**唯一来源** |
| `subAffixes` | 副词条 roll ID → GOOD 属性键、原始游戏数值 | 副词条聚合 |
| `materials` | 物品 ID → GOOD 材料键 | 背包材料翻译，**唯一来源** |

`subAffixes.value` 保留游戏原始数值：百分比类属性是比例（例如 `0.0117`），导出 GOOD 时由抓包管线换算为展示百分点（`1.17`）；固定值属性直接使用。源码不得再维护主词条或材料 ID 映射，`scripts/check-static.ps1` 会扫描并拒绝残留。

## 生成

输入是一个已通过 `genshin-data-gen build` / `verify` 校验的数据仓库目录（`AnimeGameData`、`Snap.Metadata`、`genshin-db` 三源离线融合）。生成器不在桌面端运行时依赖图中。

```powershell
cargo run -p genshin-data-gen -- pack `
    --repository <已验证的数据仓库目录> `
    --output dist `
    --overwrite
```

`dist/` 会写出 `encyclopedia-v3.json`、`encyclopedia-v3.json.deflate`、`game-data-v2.json` 与 `game-data-v2.json.deflate`。`assets/` 下的这些生成物只能由 `genshin-data-gen pack` 生成并由既有发布脚本复验，不得手工补齐或直接改写；UI/页面票未获授权不得触碰共享资产，需走独立前置/数据票（见 [agents/parallel-development-playbook.md](agents/parallel-development-playbook.md)）。四个文件提交到 `assets/` 后，`scripts/publish-encyclopedia-v3.ps1` 与 `scripts/publish-game-data.ps1` 会先用 `genshin-data-gen verify --dist dist --release-minimums` 复验，再分别发布到 `genshin-db` 与 `game-data` 发布通道。上游三源的每日自动检查、`assets/` 更新与版本化 Release 资产发布（每天 18:00 Asia/Shanghai，可手动触发）由 `.github/workflows/update-game-data.yml` 与 `scripts/update-game-data.ps1` 完成：推送 `assets/` 后或上游无更新但检测到 Release 资产缺失/与 `assets/` SHA-256 不一致（含 `.deflate` 缺失）时，脚本才调用对应发布脚本 `-Apply` 补齐，已一致的包不会重复上传，详见 [genshin-data-repository.md](genshin-data-repository.md)。

仓库快照的来源版本记录在 `game-data-v2.json` 的 `sourceRevision` 与 `generatedAt` 字段中；当前快照来自 7.2 的真实上游全量构建。提交前运行 `cargo test --locked --lib capture::game_data`，其中：

- `embedded_baseline_inflates_to_the_plain_asset_byte_for_byte` 证明内嵌 deflate 基线解压后与明文 JSON 逐字节一致；
- `bundled_document_passes_production_validation_and_exposes_v2_rows` 校验格式、版本、校验和、七张表的最低条目数与代表性映射。

## 加载与缓存

内置抓包在启动准备阶段调用 `GameData::load`。加载优先级：

1. 设置 `GENSHIN_GO_GAME_DATA`（绝对路径或相对路径）时直接读取该明文 v2 文档并完整校验，不访问网络；供隔离测试与本地排查使用。旧版 v1 文档在此接口会被拒绝。
2. 本地缓存未过期（`fetchedAt` 距今小于 24 小时）时直接使用缓存，不重复下载。
3. 缓存过期或缺失时，从 `GENSHIN_GO_GAME_DATA_URL`（默认 `https://github.com/IannTao/genshin-go/releases/download/game-data/game-data-v2.json`）下载；连接超时 8 秒、整体超时 30 秒、文档上限 8 MiB，校验通过后原子覆盖缓存。
4. 下载失败、超时、离线或新数据校验失败时，继续使用上一份有效缓存，并以 `Loaded.warning` 返回可读原因；缓存文件保持原字节不变。
5. 连缓存也不可用时，使用编译期内嵌的 `assets/game-data-v2.json.deflate`，同样返回告警；普通启动不被阻断。
6. 内嵌基线也无法解压或解析时，返回空映射与告警，抓包仍可继续运行并逐类报告缺失 ID。

运行时缓存路径是 `<应用数据目录>/game-data-v2.json`，内容为带 `fetchedAt`、文档元数据与七张表的 JSON 包装，读取时重新执行完整校验。缓存时间戳位于未来时不会被当作新鲜缓存，而是按过期缓存重新下载。

## 兼容与回滚

- 旧版 `assets/game-data.json` 与旧投影脚本已从仓库移除；`game-data.json` 发布资产与旧缓存路径 `<应用数据目录>/game-data.json` 继续保留，供旧客户端使用。当前构建不读取、不修改、也不删除它们。
- 新构建使用独立的 v2 缓存文件，旧客户端缓存不会被误解析成 v2 文档；升级后首次运行若无法联网，直接使用内嵌 v2 基线。
- `GENSHIN_GO_GAME_DATA` 现在指向 `assets/game-data-v2.json`；`scripts/check-windows.ps1`、`scripts/capture-ui.ps1` 与 `scripts/measure-memory.ps1` 已同步。
- 发布：`scripts/publish-game-data.ps1` 先运行 `genshin-data-gen verify --dist dist --release-minimums`，再上传 `game-data-v2.json` 与 `game-data-v2.json.deflate`，上传后回读两个资产并比对 SHA-256。脚本只覆盖这两个版本化资产，并断言发布前已有的资产（包括旧版 `game-data.json`）在发布后仍全部存在。每日更新工作流在推送 `assets/` 后或检测到 Release 资产缺失/与 `assets/` 不一致时自动调用该脚本 `-Apply`（包括仅 `.deflate` 缺失的补发，详见 [genshin-data-repository.md](genshin-data-repository.md)）；手工发布仍可先默认预览确认后再加 `-Apply`。
- 回滚数据：把上一份已验证的 `game-data-v2.json` 提交到 `assets/` 并重新发布即可；运行时会因新版本号/校验和变化刷新缓存。若需要立即回滚到本地副本，可删除 `<应用数据目录>/game-data-v2.json` 并设置 `GENSHIN_GO_GAME_DATA` 指向回滚文档，下一次启动即生效。
- 回滚应用：旧版本安装包仍读取 `<应用数据目录>/game-data.json` 与 `game-data` 发布中的旧资产；保留这两个通道即可无损回退。

## 缺失映射告警

解析管线通过 `GameData::resolver()` 查询映射。遇到表中不存在的 ID 时，查询返回 `None`，解析逻辑跳过该条目但继续处理其余数据；`Resolver::warnings()` 按 `武器`、`圣遗物`、`主词条`、`副词条`、`角色`、`技能`、`材料` 七类汇总缺失 ID（每类最多列 10 个，重复 ID 只记一次），返回可直接展示的中文告警。未映射的材料仍以游戏物品 ID 字符串作为安全回退键，同时产生 `材料` 类告警。

## 测试接缝

- `GENSHIN_GO_GAME_DATA`：指向 `assets/game-data-v2.json` 或隔离夹具，让根组件测试完全离线。
- `GENSHIN_GO_GAME_DATA_URL`：替换下载地址，用于本地 HTTP 夹具或调试镜像。
- `scripts/check-windows.ps1` 已注入 v2 路径并在结束后还原。
- `crates/core/src/capture/testdata/recorded_inventory.json` 通过真实 `Pipeline`（KCP 重组、登录密钥解密、protobuf 结构匹配保持不变）重放登录握手、武器/圣遗物/材料批次、角色与成就；`recorded_inventory_expected.json` 校验主词条与材料均来自 v2 表，工作台同步测试再写入隔离数据库验证四类数据入库。
