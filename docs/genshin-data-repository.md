# 游戏数据仓库生成与校验

`genshin-data-gen` 是独立的离线生成器 crate，从三个本地上游检出目录融合出**游戏数据仓库**，并用 `verify` 离线复验。它复用 [`genshin-data`](../crates/genshin-data/README.md) 的 GOOD v3 键、强类型实体、`GrowthTable` 与 `DataError`，不维护第二套 Schema。

实现与测试入口见 [crates/genshin-data-gen/README.md](../crates/genshin-data-gen/README.md)。

## 输入目录要求

| 来源 | 必需路径 | 用途 |
| --- | --- | --- |
| `AnimeGameData` | `ExcelBinOutput/AvatarExcelConfigData.json`、`WeaponExcelConfigData.json`、`ReliquarySetExcelConfigData.json`、`MaterialExcelConfigData.json`、`AchievementExcelConfigData.json`、`AchievementGoalExcelConfigData.json`、`DungeonExcelConfigData.json`、`MonsterExcelConfigData.json`、`CookRecipeExcelConfigData.json`、`CombineExcelConfigData.json` | 角色/武器/圣遗物/材料/成就/秘境/敌人/食物/合成的官方数值与文本真源 |
| `AnimeGameData` | `ExcelBinOutput/AvatarCurve*`、`WeaponCurve*`、`MonsterCurve*`、`AvatarLevel*`、`WeaponLevel*`、`AvatarExtraLevel*`、`ReliquaryLevel*`、`ReliquaryAffix*` | `core/` 曲线、经验、95/100 级消耗与圣遗物档位 |
| `AnimeGameData` | `TextMap/TextMapCHS.json`、`TextMap/TextMapEN.json` | 名称、描述与 GOOD 键派生的英文名 |
| `Snap.Metadata` | `Genshin/CHS/GachaEvent.json` | 301/302/400/500 卡池排期与常驻五星交叉校验 |
| `Snap.Metadata` | `Genshin/CHS/{Avatar/,Weapon,ReliquarySet,Reliquary,Material,Achievement,AchievementGoal,Monster,CookRecipe,Combine}.json` | 简中文本、成就版本、卡池、抓包协议映射 |
| `genshin-db` | `src/data/ChineseSimplified/`、`src/data/English/`、`src/data/stats/`、`src/data/version/` | 全分类版本号、技能/命座/精炼、官方图链与聚合字段 |

缺少可选文件时 `build` 继续执行，并把缺失文件写入覆盖率报告；缺少必填目录时直接失败。核心曲线、经验表与圣遗物档位在 `AnimeGameData` 缺失或结构不完整时会退回 `genshin-data` 的编译期基线，同时输出明确告警，不静默造数据。

## 用法

```powershell
cargo run -p genshin-data-gen -- build `
    --anime-game-data <AnimeGameData> `
    --snap-metadata <Snap.Metadata> `
    --genshin-db <genshin-db> `
    --output <数据仓库目录> `
    --game-version 7.2 `
    [--generated-at 2026-01-01T00:00:00Z] `
    [--overwrite]

cargo run -p genshin-data-gen -- verify --repository <数据仓库目录>
```

`--overwrite` 允许替换非空输出目录；未指定时输出目录非空会失败。`--generated-at` 固定生成时间，发布构建建议显式传入。

## 输出结构

```text
<输出目录>/
  manifest.json
  core/
    curves.json              角色 1–100、武器 1–90、敌人 1–200 曲线
    experience.json          角色/武器经验与 95/100 级无主的命星消耗
    growth-rules.json        标准/奇偶/星锋剑成长规则
    artifact-tiers.json      圣遗物主词条 0–20 级与副词条档位
    capture-protocol.json    角色/技能/武器/圣遗物/主词条/副词条/材料映射
    gacha.json               301/302/400/500 卡池与常驻五星
  locales/zh-CN/
    characters.json
    weapons.json
    artifact-sets.json
    materials.json
    domains.json
    enemies.json
    achievements.json
    achievement-groups.json
    foods.json
    crafts.json
  reports/
    conflicts.json           三源字段冲突与裁决结果
    coverage.json            缺字段、缺文件与基线回退告警
```

每个领域文件都是 `{"schemaVersion":1,"domain":"...","entries":[...]}`；`core/` 文件同样带 `schemaVersion` 与 `domain`。根 `manifest.json` 记录：

- `format`（`genshin-go-data-repository`）与 `version`（当前 `1`）；
- `gameVersion`、`generatedAt`；
- `sources`：三源 `revision`（有 git 时取 HEAD，无 git 时记为 `dir:<目录名>`）、`identifier` 与可选 `commitTime`；
- `counts`：各分类与核心表计数；
- `files`：除 `manifest.json` 自身外每个输出文件的相对路径、字节数与 SHA-256。

## 确定性保证

- 所有实体按内部 ID、`sortOrder` 或阶段序号排序；核心表按等级/星级排序；卡池按类型、开始时间、版本与期数排序。
- JSON 使用 `serde_json` 的稳定 pretty 输出，字段顺序由结构体声明顺序固定；文件集合用 `BTreeMap` 排序。
- `generatedAt` 策略：显式 `--generated-at` 优先；否则取三源 git 提交时间最大值；无 git 时固定为 `1970-01-01T00:00:00Z`。
- 相同输入、相同参数连续构建两次，全部文件逐字节一致；集成测试 `second_build_is_byte_identical` 断言该契约。

## 冲突裁决

字段级优先级固定为 `AnimeGameData > Snap.Metadata > genshin-db`：

1. 高优先级来源提供非空值时直接采用，不覆盖空值。
2. 低优先级来源提供不同非空值时保留高优先级值，并把双方来源、字段与值写入 `reports/conflicts.json`。
3. 低优先级来源只在字段缺失时补齐。
4. 三源都缺少必填字段时 `build` 失败；缺少可选文案/图标时写入 `reports/coverage.json`。

## GOOD 键与碰撞门禁

- 默认规则：保留 ASCII 字母数字，按空格切分并首字母大写，删除标点且不因标点另起词；例如 `Crimson Witch of Flames` → `CrimsonWitchOfFlames`，`Hero's Wit` → `HerosWit`。
- 显式例外表只有空/荧共享 `Traveler` 与摩拉等极少数官方偏差。
- 同一领域内两个内部 ID 派生出相同 GOOD 键时立即失败，错误同时写出键名、两个来源与两个内部 ID，不静默覆盖。

## 校验门禁

`verify` 不读取任何上游目录，按以下顺序失败即返回非零退出码：

1. `manifest.json` 格式/版本、路径安全与文件集合完整性；
2. 每个文件的字节数、SHA-256 与 manifest 一致；
3. 每个领域/核心文件强类型反序列化，重建 `EntityCatalog` 与 `GrowthTable`；
4. `EntityCatalog::validate` 与索引构建（重复内部 ID、GOOD 键、成就阶段 ID）；
5. 分类非空、曲线/经验/圣遗物/卡池/常驻五星阈值；
6. 材料、成就合辑、秘境怪物、食物角色/基础料理与抓包套装键的引用存在性；
7. manifest 计数与实际条目数一致。

## 测试接缝

```powershell
cargo test -p genshin-data-gen
cargo clippy -p genshin-data-gen --all-targets -- -D warnings
```

- `tests/data/{anime,snap,genshin-db}`：最小隔离夹具，覆盖 `build → verify`、冲突裁决、缺字段告警、二次构建零 diff、哈希篡改、缺失文件与键碰撞 fail-closed。
- `src/convert.rs` 单测覆盖旅行者 7 元素技能库、奇偶/星锋剑规则与 `AvatarExtraLevelExcelConfigData` 混淆字段结构校验。
- `real_upstream_build` 为 `#[ignore]` 用例，设置 `GENSHIN_DATA_GEN_ANIME_GAME_DATA`、`GENSHIN_DATA_GEN_SNAP_METADATA`、`GENSHIN_DATA_GEN_GENSHIN_DB` 后手动执行。

## 依赖隔离

`genshin-data-gen` 只依赖 `genshin-data`、`serde`、`serde_json`、`sha2` 与 `thiserror`，不依赖 UI、网络或平台 crate。`scripts/check-static.ps1` 会：

- 扫描 `apps/desktop`、`crates/workbench`、`crates/core`、`crates/ui` 与隔离夹具清单，禁止出现 `genshin-data-gen`；
- 对 `nsh-app-genshin-go` 与 `genshin-go-workbench` 执行 `cargo tree -e normal`，断言依赖图不含 `genshin-data-gen`。
