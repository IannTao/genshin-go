# 游戏数据仓库生成与校验

`genshin-data-gen` 是独立的离线生成器 crate，从三个本地上游检出目录（外加可选的观测枢离线图标快照）融合出**游戏数据仓库**，再裁剪为两套客户端版本化产物，并用 `verify` 离线复验。它复用 [`genshin-data`](../crates/genshin-data/README.md) 的 GOOD v3 键、强类型实体、`GrowthTable`、`GamePack` / `GameDataTable` 容器与 `DataError`，不维护第二套 Schema。

实现与测试入口见 [crates/genshin-data-gen/README.md](../crates/genshin-data-gen/README.md)。

## 输入目录要求

| 来源 | 必需路径 | 用途 |
| --- | --- | --- |
| `AnimeGameData` | `ExcelBinOutput/AvatarExcelConfigData.json`、`WeaponExcelConfigData.json`、`ReliquarySetExcelConfigData.json`、`MaterialExcelConfigData.json`、`AchievementExcelConfigData.json`、`AchievementGoalExcelConfigData.json`、`DungeonExcelConfigData.json`、`MonsterExcelConfigData.json`、`CookRecipeExcelConfigData.json`、`CombineExcelConfigData.json` | 角色/武器/圣遗物/材料/成就/秘境/敌人/食物/合成的官方数值与文本真源 |
| `AnimeGameData` | `ExcelBinOutput/AvatarCurve*`、`WeaponCurve*`、`MonsterCurve*`、`AvatarLevel*`、`WeaponLevel*`、`AvatarExtraLevel*`、`ReliquaryLevel*`、`ReliquaryAffix*` | `core/` 曲线、经验、95/100 级消耗与圣遗物档位 |
| `AnimeGameData` | `TextMap/TextMap_MediumCHS.json`、`TextMap_MediumEN.json`（与 Excel 哈希对齐；同时合并 `TextMapCHS/EN.json` 作回退） | 名称、描述与 GOOD 键派生的英文名 |
| `Snap.Metadata` | `Genshin/CHS/GachaEvent.json` | 301/302/400/500 卡池排期与常驻五星交叉校验 |
| `Snap.Metadata` | `Genshin/CHS/{Avatar/,Weapon,ReliquarySet,Reliquary,Material,Achievement,AchievementGoal,Monster,CookRecipe,Combine}.json` | 简中文本、成就版本、卡池、抓包协议映射 |
| `genshin-db` | `src/data/ChineseSimplified/`、`src/data/English/`、`src/data/stats/`、`src/data/version/` | 全分类版本号、技能/命座/精炼、官方图链与聚合字段 |
| 观测枢快照（可选） | `--observation-snapshot <snapshot.json>` | `channel_id=189` 静态列表的已缓存扁平快照，补齐官方 CDN 图标 |

缺少可选文件时 `build` 继续执行，并把缺失文件写入覆盖率报告；缺少必填目录时直接失败。核心曲线、经验表与圣遗物档位在 `AnimeGameData` 缺失或结构不完整时会退回 `genshin-data` 的编译期基线，同时输出明确告警，不静默造数据。

## 观测枢离线快照

观测枢快照是**数据维护者的离线输入**，不是桌面启动器运行期依赖。`fetch` 会下载 `channel_id=189` 静态列表并扁平化为以下格式；`build` 只读取这个已缓存文件，不做任何联网：

```json
{
  "channelId": 189,
  "fetchedAt": "2026-01-02T03:04:05Z",
  "entries": [
    {
      "kind": "domain",
      "name": "椛染之庭",
      "iconUrl": "https://webstatic.mihoyo.com/upload/op/domain/autumn-hunti.png"
    }
  ]
}
```

`kind` 支持 `character`、`weapon`、`artifact-set`、`domain`、`enemy`、`material`、`food`、`achievement-group`。匹配规则：

- 秘境按 `genshin-db` 的**入口名**（`entrance`）匹配，缺失时回退秘境显示名；
- 敌人、材料、食物、成就合辑按简体中文名精确匹配；
- 角色、武器、圣遗物只在官方图链缺失时作为兜底；
- 合成材料自身没有图标时，复用“消费它的配方所产出材料”的已解析图标；
- 未命中的条目保留 `iconName`，`iconUrl` 为空，绝不编造 URL。

所有写入仓库的 `iconUrl`（包括来自 `genshin-db` 的）都必须满足：HTTPS，且主机为 `mihoyo.com`、`hoyoverse.com`、`hoyolab.com`、`yuanshen.com` 或其子域。第三方域名会在 `build` 阶段直接失败（非零退出），不会写入任何文件。快照文件的抓取时间与 SHA-256 写入根 `manifest.json` 的 `observation` 字段。

## 用法

```powershell
cargo run -p genshin-data-gen -- build `
    --anime-game-data <AnimeGameData> `
    --snap-metadata <Snap.Metadata> `
    --genshin-db <genshin-db> `
    --output <数据仓库目录> `
    --game-version 7.2 `
    [--observation-snapshot <snapshot.json>] `
    [--generated-at 2026-01-01T00:00:00Z] `
    [--overwrite]

cargo run -p genshin-data-gen -- pack `
    --repository <数据仓库目录> `
    --output dist `
    [--overwrite]

cargo run -p genshin-data-gen -- verify `
    [--repository <数据仓库目录>] `
    --dist dist `
    [--release-minimums]

# 数据维护者联网辅助；桌面端运行期绝不调用
cargo run -p genshin-data-gen -- fetch `
    --anime-game-data <AnimeGameData> `
    --snap-metadata <Snap.Metadata> `
    --genshin-db <genshin-db> `
    --observation-output <snapshot.json> `
    [--retries 3] [--skip-git] [--skip-observation]
```

`--overwrite` 允许替换非空输出目录；未指定时输出目录非空会失败。`--generated-at` 固定生成时间，发布构建建议显式传入。`fetch` 在上游目录已是 git 检出时执行 `git pull --ff-only`，否则 `git clone --depth 1`；观测枢下载使用系统 `curl`，失败按 `--retries` 重试，也可用 `--skip-observation` / `--skip-git` 跳过。

## 每日上游更新与自动发布（GitHub Actions）

`.github/workflows/update-game-data.yml` 每天 **18:00 Asia/Shanghai**（cron `0 10 * * *`，GitHub 调度使用 UTC）自动检查上游并同步版本化 Release 资产，也支持手动 `workflow_dispatch`：

1. **检测更新**：读取 `assets/game-data-v2.json` 与 `assets/encyclopedia-v3.json` 头部记录的 `gameVersion` 与 `sourceRevision`（`animeGameData@<sha>;genshinDb@<sha>;snapMetadata@<sha>`），再用 `git ls-remote <上游> HEAD` 对比三个上游默认分支 HEAD：`DimbreathBot/AnimeGameData`、`SnapHutaoRemasteringProject/Snap.Metadata` 与 `theBowja/genshin-db`。
2. **无更新时仍刷新覆盖表与核对 Release**：三个 SHA 全部与仓库记录一致时不构建、不克隆、不生成数据产物；但未指定 `-CheckOnly`/`-NoPush` 时仍会运行 `scripts/refresh-official-icon-overrides.mjs` 每日刷新 `assets/official-icon-overrides.json`（有变化时用 `github-actions[bot]` 身份创建 `chore(data): 刷新官方图标覆盖表（YYYY-MM-DD）` 提交并推送；无变化或刷新失败则不提交），随后仍执行下文第 5 步的 Release 资产核对，因此也能自动修复历史上“已提交 `assets/` 但漏发资产”（例如缺少 `.deflate`）的漂移。
3. **有更新时重新生成**：脚本 `scripts/update-game-data.ps1` 用 blobless + sparse checkout 只检出生成器需要的路径（AnimeGameData 的 `ExcelBinOutput` 必要文件与四个 CHS/EN TextMap，Snap.Metadata 的 `Genshin/CHS` 与所需 `Genshin/EN` 文件，genshin-db 的 12 类简中/英文资料及 `stats`、`version`），避免下载上游仓库中与生成无关的数 GB 资源。随后以 `cargo build --locked --release -p genshin-data-gen` 构建；`gameVersion` 默认从 `genshin-db` 的 `src/data/version/*.json` 自动识别最高 `major.minor`（可用 `-GameVersion` 显式覆盖），`generatedAt` 取当前 UTC，依次运行 `build` → `verify --repository` → `pack` → `verify --dist --release-minimums`（不读取观测枢快照）。
4. **刷新图标覆盖表、提交与推送**：将四个 `dist/` 产物复制到 `assets/` 后，自动运行 `node scripts/refresh-official-icon-overrides.mjs` 刷新 `assets/official-icon-overrides.json`：只追加缺失项或更新经 `HEAD` 实测 `200 image/*` 的新地址，刷新失败、缺少 Node.js 或单条暂未命中时输出明确日志并保留既有已验证覆盖项（不破坏、不清空、不中止日更）；脚本输出变更/保留/缺口统计与未命中详情。随后只有 `git diff` 确认四个产物或覆盖表内容实际变化时才用 `github-actions[bot]` 身份提交到 `main`（提交信息包含上游旧/新 SHA、`gameVersion`、`generatedAt`、四个产物的字节数/SHA-256，以及覆盖表变化摘要）。推送前 `fetch` + `rebase origin/main`，推送失败最多重试 3 次；rebase 冲突、校验失败或推送失败都会中止并以非零退出码使工作流失败。同一时间只运行一个更新任务（`concurrency.group = update-game-data`）。工作流拥有 `contents: write` 权限，通过仓库默认 `GITHUB_TOKEN` 直接推送到 `main`；更新步骤前会检查 `node` 可用性，缺失时仅告警。
5. **自动发布版本化 Release 资产**：推送成功之后（以及上游无更新或生成产物与现有 `assets/` 一致时），`scripts/update-game-data.ps1` 调用 `Sync-ReleaseAssets` 核对两个固定标签 Release 的版本化资产与仓库 `assets/` 的 SHA-256：
   - `genshin-db`：`encyclopedia-v3.json`、`encyclopedia-v3.json.deflate` 与 `official-icon-overrides.json`；
   - `game-data`：`game-data-v2.json` 与 `game-data-v2.json.deflate`。

   脚本通过 `gh release view <tag> --repo IannTao/genshin-go --json assets` 读取 Release 资产的 SHA-256 摘要（工作流步骤注入 `GH_TOKEN: ${{ github.token }}`，`contents: write` 即可）。任意资产**缺失**（含 `.deflate` 或覆盖表缺失）、**摘要缺失**或**SHA-256 与仓库 `assets/` 不一致**时，才会把对应发布包的资产暂存到独立临时 `dist` 并调用发布脚本补发：`scripts/publish-encyclopedia-v3.ps1 -Dist <stage> -Apply`（含 `official-icon-overrides.json`）或 `scripts/publish-game-data.ps1 -Dist <stage> -Apply`；已经一致的包不会重复上传，全部一致时日志会输出“无需发布，Release 资产与 assets 一致”。发布脚本继续作为单一事实源，负责 `genshin-data-gen verify --dist ... --release-minimums`、上传、回读 SHA-256 校验与旧资产并存保护（`encyclopedia.json`、`game-data.json` 永不删除）。发布完成后脚本再次读取 Release 摘要复核各资产均与仓库 `assets/` 一致。发布或复核失败会带发布包名与恢复指引非零退出，不会静默成功。`assets/official-icon-overrides.json` 同时编译期内嵌进工作台二进制随新客户端应用构建分发；在线自动更新仍只拉取 `encyclopedia-v3.json`，旧客户端需升级应用版本获得新内嵌覆盖表（详见 [genshin-db.md](genshin-db.md)）。
6. **日志摘要**：运行日志会打印每个上游的旧版本 → 新版本、`sourceRevision`、生成分类计数、四个产物的字节数和 SHA-256、官方图标覆盖表刷新摘要（新增/更新/保留/移除与缺口计数、未命中详情；失败告警），以及每个 Release 包的无需发布/需要发布原因与发布后复核结果。

`publish-encyclopedia-v3.ps1` 与 `publish-game-data.ps1` 的手动入口保持原样（默认只预览，`-Apply` 才上传）；需要人工补发或发布例外数据时仍可单独运行。自动流程失败后，可按错误日志中的包名在本地复验并手动补发，再用 `gh release view <tag> --repo IannTao/genshin-go --json assets` 与 Nightly 的 `verify-data-packs` 确认。脚本入口：

```powershell
# 只读检测上游是否有更新（不克隆、不生成、不提交，也不检查或发布 Release）
pwsh -NoProfile -File ./scripts/update-game-data.ps1 -CheckOnly

# 离线自测（sourceRevision 解析、资产头读取、变更比较、Release 资产核对与自动发布编排、图标覆盖表刷新失败告警）
pwsh -NoProfile -File ./scripts/update-game-data.ps1 -SelfTest

# 本地完整演练：生成、校验并在本地提交，但不 push，也不核对或发布 Release
pwsh -NoProfile -File ./scripts/update-game-data.ps1 -NoPush
```

手动触发工作流：在 GitHub 仓库的 Actions → **Update game data** → **Run workflow**（分支选 `main`），或执行 `gh workflow run update-game-data.yml --repo IannTao/genshin-go --ref main`；用 `gh run list --workflow update-game-data.yml --repo IannTao/genshin-go` 与 `gh run view <run-id> --log` 查看结果。即使上游无更新，手动触发也会核对并补齐缺失或漂移的 Release 资产；若两者都一致，日志会明确输出“无需发布”。若 `main` 分支保护阻止 Actions 直接推送，工作流会在提交推送阶段非零失败，需要允许 `GITHUB_TOKEN` 推送或调整分支保护。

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
- `observation`：可选，观测枢快照的 `fetchedAt` 与文件 SHA-256；
- `counts`：各分类与核心表计数；
- `files`：除 `manifest.json` 自身外每个输出文件的相对路径、字节数与 SHA-256。

`pack` 只从已验证仓库读取，向 `dist/` 写出 4 个客户端产物：

```text
dist/
  encyclopedia-v3.json            GamePack<EntityCatalog>，format 3
  encyclopedia-v3.json.deflate    上述明文的 raw deflate 基线
  game-data-v2.json               GameDataTable，format 2（7 张映射表）
  game-data-v2.json.deflate       上述明文的 raw deflate 基线
```

两套 JSON 都是紧凑 UTF-8，末尾 `checksum` 为除该成员外全部字节加对象结尾 `}` 的小写 SHA-256；编码完全复用 `genshin-data::container`。资料包正文裁剪为客户端实体目录（10 个资料分类 + `growthTable`），数据表正文裁剪为抓包所需 7 张映射表，不包含冲突报告、覆盖率报告或仓库清单。

## 确定性保证

- 所有实体按内部 ID、`sortOrder` 或阶段序号排序；核心表按等级/星级排序；卡池按类型、开始时间、版本与期数排序。
- JSON 使用 `serde_json` 的稳定 pretty 输出，字段顺序由结构体声明顺序固定；文件集合用 `BTreeMap` 排序。
- `generatedAt` 策略：显式 `--generated-at` 优先；否则取三源 git 提交时间最大值；无 git 时固定为 `1970-01-01T00:00:00Z`。
- 相同输入、相同参数连续构建两次，全部文件逐字节一致；集成测试 `second_build_is_byte_identical` 与 `second_pack_is_byte_identical` 断言该契约。

## 冲突裁决

字段级优先级固定为 `AnimeGameData > Snap.Metadata > genshin-db`：

1. 高优先级来源提供非空值时直接采用，不覆盖空值。
2. 低优先级来源提供不同非空值时保留高优先级值，并把双方来源、字段与值写入 `reports/conflicts.json`。
3. 低优先级来源只在字段缺失时补齐。
4. 观测枢快照只在 `iconUrl` 缺失时补齐，不覆盖已有官方图链。
5. 三源都缺少必填字段时 `build` 失败；缺少可选文案/图标时写入 `reports/coverage.json`。

### 主词条类型映射

圣遗物主词条先按类型语义映射到 GOOD `StatKey`，再写出属性 ID 键：`Snap.Metadata` 的 `ReliquaryMainAffix.json` 使用 `FightPropType` 数值（例如 `43` → `dendro_dmg_`），`AnimeGameData` 的 `ReliquaryMainPropExcelConfigData.json` 使用同义字符串（例如 `FIGHT_PROP_GRASS_ADD_HURT`），两者共用同一张类型映射表；`Type` 50–56 是元素/物理抗性（`*_SUB_HURT`），GOOD 没有对应属性键，按未映射跳过。

## 文本映射与 GOOD 键

### 文本映射选择

`AnimeGameData/TextMap` 下有两套英文/中文映射：`TextMap{LANG}.json` 是对话与界面文本的独立抽取，键不在 `ExcelBinOutput` 的 `*TextMapHash` 命名空间内；`TextMap_Medium{LANG}.json` 才与 Excel 的命名空间一致（例如 `MaterialExcelConfigData` ID 101 的 `Character EXP` / `角色经验` 只存在于 Medium 映射）。生成器按 `TextMap_Medium{LANG}.json` + `TextMap{LANG}.json` 合并读取，Medium 优先，缺失字段回退到旧文件，因此不会因为上游拆分文本而丢失名称。

### 键派生

- 默认规则：保留 ASCII 字母数字，按空格切分并首字母大写，删除标点且不因标点另起词；例如 `Crimson Witch of Flames` → `CrimsonWitchOfFlames`，`Hero's Wit` → `HerosWit`。GOOD 键必须以大写字母开头，数字开头的名称加固定 `Item` 前缀：`1000 Years of Loneliness` → `Item1000YearsOfLoneliness`。
- 显式例外表（`src/derive.rs` 的 `EXCEPTIONS`）登记官方共用键与同名变体：
  - 空/荧共享 `Traveler`；摩拉固定 `Mora`；
  - Enkanomiya 五种「键纹」共享英文名 `Key Sigil`，按 genshin-db 的 `dupealias` 固定为 `KeySigil0`…`KeySigil4`（ID 100934–100938）；
  - 新版本新增同名变体但旧 ID 已发布无后缀键时（7.3 的 `FestiveCheer` ID 402/408、`HappyDays` ID 318203/318221、`Linnea` ID 4130 与 326148/330148/334148、`ReadyAndRelaxed` ID 318205/318224），保留旧 ID 的既有键，只在例外表为新 ID 登记 `material_variant_key` 风格的固定键（如 `FestiveCheer408`）；
  - 生日蛋糕 `CakeForTraveler0`…`6`、恒月/虹月/霜月印磐 `EvermoonSeal0`…`2`、`IrismoonSeal0`…`2`、`FrostMoonSeal0`…`2`；
  - 剧情武器「一心传」名刀 `PrizedIsshinBlade0`…`2`（ID 11419–11421）。
- 材料英文名缺失（或名称无 ASCII 字符）时使用稳定合成键 `VirtualMaterial<内部 ID>`，并在 `reports/coverage.json` 逐条记录；不编造英文名。
- 材料英文名被多个内部 ID 共享时，只有基键出现在 `src/material_collision_allowlist.rs` 的已审阅清单中才追加内部 ID（`material_variant_key`），例如 `AncientIronCoin145`、`AncientIronCoin168`、TCG 卡面 `HuTao326037`。清单由 7.2 三源全量生成并随 7.3 新同名家族扩展；新增基键必须先审阅上游条目并登记，否则 `build` 仍以 `GOOD 键碰撞` 失败。登记步骤：先让 `build` 报出冲突键与多个 ID，确认它们确实是不同物品；若所有 ID 都是新条目，把 `derive_key` 后的基键名追加到清单，若其中已有旧条目发布过无后缀键，则保留旧键并只在 `derive.rs` 例外表为新 ID 登记固定键。
- 角色、武器、圣遗物与其他领域不做 ID 后缀兜底：未登记撞键一律 fail-closed。唯一例外是显式登记的重复行（空/荧与版本旅行者、Ineffa/Columbina 的 1009xxx 测试行、无独立 genshin-db 条目的 11429/11506），以及没有天赋/命座库的奇偶人偶 10000117/10000118；它们会跳过并写入覆盖率报告。
- 冲突错误固定输出「冲突键 + 两个来源 + 两个内部 ID + 建议修复」，不静默覆盖。

### 显式排除与未发布数据

- 三条来源都没有显示名称的材料占位行（7.2：`2800`、`101555`、`101556`、`101557`、`121117`、`121534`）列在 `KNOWN_UNNAMED_MATERIALS`，跳过并写覆盖率报告；清单外的新无名字段仍会使 `build` 失败。
- 角色、武器、圣遗物、秘境、敌人、成就/合辑、食物、合成只保留在 `Snap.Metadata` 或 `genshin-db` 有发布记录的条目；仅 AnimeGameData 存在的测试/未发布行（如 `(test)` 武器、`(Trial)` 角色、15000 空圣遗物套装）跳过并逐条记录。
- 材料缺少品阶时按 1 星处理并写覆盖率报告；这条规则只适用于材料，其他领域的必填字段仍 fail-closed。
- 秘境怪物列表会跳过不在已发布敌人目录中的 ID，避免悬空引用。

## 校验门禁

`verify` 不读取任何上游目录；指定 `--repository` 时校验数据仓库，指定 `--dist` 时校验打包产物，二者可同时使用。按以下顺序失败即返回非零退出码：

1. `manifest.json` 格式/版本、路径安全与文件集合完整性；
2. 每个文件的字节数、SHA-256 与 manifest 一致；
3. 每个领域/核心文件强类型反序列化，重建 `EntityCatalog` 与 `GrowthTable`；
4. `EntityCatalog::validate` 与索引构建（重复内部 ID、GOOD 键、成就阶段 ID）；
5. 分类非空、曲线/经验/圣遗物/卡池/常驻五星阈值；
6. 材料、成就合辑、秘境怪物、食物角色/基础料理与抓包套装键的引用存在性；
7. manifest 计数与实际条目数一致。

指定 `--dist` 时额外校验 4 个打包产物：

1. `GamePack<EntityCatalog>` 与 `GameDataTable` 的 format/version/末尾 SHA-256；
2. `.deflate` 解压后与明文**逐字节一致**；
3. 强类型反序列化、`EntityCatalog::validate` 与索引构建；
4. 10 个资料分类与 7 张映射表的最低条目数。夹具规模默认每类至少 1 条；`--release-minimums` 切换到发布阈值（角色 100、武器 200、材料 700、成就 1200 等）。

## 测试接缝

```powershell
cargo test -p genshin-data-gen
cargo clippy -p genshin-data-gen --all-targets -- -D warnings
```

- `tests/data/{anime,snap,genshin-db}`：最小隔离夹具，覆盖 `build → verify`、冲突裁决、缺字段告警、二次构建零 diff、哈希篡改、缺失文件与键碰撞 fail-closed。
- `tests/build.rs` 的回归夹具覆盖：显式排除清单内的未命名材料被跳过并写覆盖率报告；清单外的未命名材料仍失败；`KeySigil0`…`KeySigil4` 正例；未登记的材料同名碰撞（`TwinTestRelic`）仍输出冲突键、两个 ID 与修复建议。
- `tests/data/observation/snapshot.json`：观测枢快照夹具，覆盖五类图标补齐、角色/武器/圣遗物兜底、manifest 抓取时间与 SHA-256、`build → pack → verify` 端到端，以及第三方域名注入的非零退出。
- `src/convert.rs` 单测覆盖旅行者 7 元素技能库、奇偶/星锋剑规则与 `AvatarExtraLevelExcelConfigData` 混淆字段结构校验。
- `real_upstream_build` 为 `#[ignore]` 用例，设置 `GENSHIN_DATA_GEN_ANIME_GAME_DATA`、`GENSHIN_DATA_GEN_SNAP_METADATA`、`GENSHIN_DATA_GEN_GENSHIN_DB`（可选 `GENSHIN_DATA_GEN_OBSERVATION_SNAPSHOT`）后手动执行，并继续跑 `pack` 与发布阈值校验。7.2 实测（AnimeGameData `a311cd77`、Snap.Metadata `5acafba6`、genshin-db `8e5badd6`）：`build` 18 个文件、`verify` 通过，`pack` 4 个产物、`verify --release-minimums` 通过；资料分类计数为角色 123、武器 256、圣遗物 65、材料 10673、秘境 284、敌人 493、成就 1909、成就合辑 75、食物 409、合成 297。

## 内存基线

`examples/pack_memory.rs` 是只依赖 `genshin-data` 的解析 harness，不启动 UI：

```powershell
cargo run --release -p genshin-data-gen --example pack_memory -- dist/encyclopedia-v3.json
```

输出 `parsed pack: heap now … MiB, peak … MiB`。旧动态键值树基线为 32.11 MiB（`docs/performance/baseline.md`）。`#142` 的运行时常驻探针 `cargo run --release -p genshin-go-core --example mem_probe` 在释放解压源文本后测得强类型 `Data` 常驻 **11.52 MiB**，满足**应用级 ≤12 MiB** 门槛；本轮只记录运行时与仓库/产物规模，不伪造应用级结论。

## 依赖隔离

`genshin-data-gen` 只依赖 `genshin-data`、`serde`、`serde_json`、`sha2` 与 `thiserror`，不依赖 UI、网络或平台 crate。`scripts/check-static.ps1` 会：

- 扫描 `apps/desktop`、`crates/workbench`、`crates/core` 与隔离夹具清单，禁止出现 `genshin-data-gen`；
- 对 `nsh-app-genshin-go` 与 `genshin-go-workbench` 执行 `cargo tree -e normal`，断言依赖图不含 `genshin-data-gen`。
