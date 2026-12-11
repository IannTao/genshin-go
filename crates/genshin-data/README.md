# genshin-data

启动器与离线数据生成器共享的纯数据层：强类型 Schema、版本化文档容器、运行期索引与试算规则的唯一归属地。

## 依赖边界

本 crate **零界面、零网络、零平台特定依赖**：

- 禁止依赖 `nsh-*`、`reqwest`、`hyper`、`tokio` 等 UI / 网络 / 异步运行时 crate；
- 禁止依赖 `windows`、`winapi`、`objc2`、`cocoa`、`gtk`、`glib`、`winit` 等 GUI 或操作系统专用 crate；
- 禁止声明 `[target.*]` 平台条件依赖；
- 源码不得直接使用 `std::fs`、`std::net` 或 `std::process`（`std::io` 仅用于 deflate 编解码）。

允许的依赖只服务于纯数据处理：`serde` / `serde_json` 负责序列化，`thiserror` 定义结构化错误，`sha2` 计算校验和，`flate2` 处理 raw deflate。`scripts/check-static.ps1` 会解析本 crate 的 `Cargo.toml` 与源码，一旦出现上述依赖或 API 即失败。

需要读写磁盘、访问网络或渲染界面的代码留在 `crates/core`、`crates/workbench` 或生成器中，由调用方把字节交给本 crate。

## 模块

| 模块 | 职责 |
| --- | --- |
| `container` | 游戏资料包 v3 与游戏数据表 v2 容器、raw deflate 编解码、末尾 SHA-256 校验 |
| `error` | `thiserror` 结构化错误 `DataError`，每个加载阶段一个语义变体 |
| `keys` | GOOD v3 键、封闭部位/词条枚举与内部整数主键 |
| `entities` | 全领域强类型实体模型：角色技能库、武器、圣遗物套装、材料、秘境、敌人、成就、成就合辑、食物与合成配方，含类型化图标字段与索引投影 |
| `index` | GOOD 键 ↔ 内部 ID、成就阶段、材料反查与中文搜索索引 |
| `growth` | 特殊成长规则、角色 1–100 / 武器 1–90 / 敌人曲线、经验表、95/100 级额外消耗、圣遗物主副词条档位与完整卡池历史 |
| `calc` | 角色 / 武器 / 圣遗物试算与档位查询：面板属性、天赋倍率、命座加成、精炼与养成材料汇总 |

## 实体模型

`entities::EntityCatalog` 是**游戏资料包** v3 的类型化正文，由容器 `GamePack<EntityCatalog>` 负责格式、版本与校验和封装。它覆盖：

- `characters`：角色实体内聚 `skillDepots`。普通角色是 `CharacterDepots::Single`，恰好挂一个 `SkillDepot`；旅行者（空 `10000005` / 荧 `10000007`）是 `CharacterDepots::Traveler`，固定持有 7 个元素技能库。
- 每个 `SkillDepot` 含普攻、战技、爆发（`labels` 模板与 1–15 级 `scaling` 参数）、固有天赋、1–6 层命座和天赋升级材料消耗；角色另含突破材料消耗。
- `weapons`：类型、稀有度、基础攻击、可选 `StatKey` 副属性与数值、命名成长曲线、1–5 阶精炼被动与突破材料。
- `artifact_sets`：1/2/4 件套效果、可出部位、5 个部位文案与 5 个部位图标。
- `materials`：分类、稀有度、来源、掉落秘境与开放日；`domains`、`enemies`、`achievements`、`achievement_groups`、`foods`、`crafts` 各自保留强类型奖励、敌人、阶段与配方字段。

图标统一使用 `iconName` / `iconUrl`（`Icon`），角色另有 `sideIconName` / `sideIconUrl`，武器另有 `ascensionIconName` / `ascensionIconUrl`，圣遗物另有 `flowerIconName`、`plumeIconName`、`sandsIconName`、`gobletIconName`、`circletIconName` 及对应 `*IconUrl`。

旅行者同时保留三套键：每个元素技能库的 GOOD 键（`TravelerAnemo` 等）、既有本地养成兼容键（`traveler-702` .. `traveler-708`，见 `TravelerGrowthKey`），以及统一配装位置键 `Traveler`（角色主键与 `TravelerDepots::loadout_key`）。`Character::good_key_aliases` 暴露 7 个元素 GOOD 键；`EntityCatalog::to_index_source` 会把它们写入 `CharacterRecord::aliases`，因此 `GameDataIndex::resolve_character_key("TravelerAnemo")` 仍能解析到同一内部 ID。

未知枚举值与非可选字段缺失通过既有 `DataError` 变体报错，不使用静默默认值。`Character::validate` / `EntityCatalog::validate` 额外拒绝元素重复、成长键与元素不匹配、非 `Traveler` 配装键以及非旅行者 ID 冒充旅行者等结构错误。

## 成长规则与档位表

`growth::GrowthTable` 汇总纯数据与查询函数，并可通过 `EntityCatalog::growth_table`（线上字段 `growthTable`）可选字段随游戏资料包一起进入容器；不携带成长数据时该字段为 `None`，也不与既有资料包的 `growth` 子集字段冲突。`GrowthTable::baseline()` 解析编译期内嵌的 `data/growth.json` 并缓存，调用方无需读盘。

- **特殊成长规则**：`GrowthRule` 区分 `Standard`、奇偶 `10000117` / `10000118` 与任务里程碑星锋剑 `11521`；`GrowthRule::from_key` 对未知规则返回 `DataError::UnknownEnumValue`。星锋剑的固定等级由 `STARFANG_SWORD_LEVELS`（1/20/40/60/80/90）提供。
- **等级曲线**：`CharacterCurve` 覆盖 1–100 级（四星 / 五星 HP 与 ATK 倍率），`WeaponCurve` 覆盖 1–90 级（1–5 星攻击曲线与 1–3 星暴击曲线），`EnemyCurve` 覆盖 1–200 级的 HP / ATK / DEF 等 15 条曲线。越界等级返回 `LevelOutOfRange`，不返回 0。
- **经验表**：`CharacterExperience` 与 `WeaponExperience` 保存累计经验，`cumulative` / `required` / `between` 查询单个等级、单级需求与区间需求；角色 91–100 级没有经验需求，只走额外突破消耗。
- **95/100 级额外消耗**：`ExtraLevelCostTable` 记录材料 `104300`（无主的命星）在 95 级消耗 1 个、100 级消耗 2 个，`between(90, 100)` 返回累计 3 个；`GrowthTable::character_level_cost` 同时返回经验与命星消耗，展示 90–100 级只消耗命星、不再需要经验的生效点。越界等级与倒序区间分别报错。
- **圣遗物档位**：`ArtifactMainStatTable` 提供 1–5 星、0–20 级主词条数值，`ArtifactSubStatTable` 提供各星级副词条的滚落档位；缺失词条返回 `MissingTableEntry`。
- **祈愿数据**：`GachaTable` 保存 301/302/400/500 共 304 条完整卡池历史（版本、顺序、中文标题、起止时间与 UP 五星/四星 ID），`standard_five_stars` 保存 8 名常驻五星角色与 10 把常驻五星武器。

`data/growth.json` 的经验曲线与卡池历史分别来自仓库既有 `scripts/growth-rules.json` 与 MIT 许可的公开祈愿历史数据，等级曲线与圣遗物档位来自 MIT 许可的 `dvaJi/genshin-data` 共享表；来源说明见 `data/README.md`。

## 试算引擎

`calc` 只接收实体与 `GrowthTable` 引用，返回所有权结果，不修改实体、不读盘、不访问网络。`Character` 通过 `baseStats` / `ascensionStats` / `specializedStat` 记录角色 1 级面板与各突破阶段加成，`Weapon` 通过 `baseSecondaryStat` / `attackCurve` / `secondaryCurve` / `ascensionStats` 记录副属性数值与命名成长曲线；`weaponCurve.families` 保存 `GROW_CURVE_ATTACK_301` 等上游曲线族的每级倍率。

- **角色**：`character_stats` 按 `base × 等级曲线 + 突破加成` 计算 HP / 攻击 / 防御，防御使用 HP 曲线；`character_growth_cost` 汇总 1–目标等级的突破材料、天赋 2–目标等级材料、累计经验与 `extraLevelCosts` 命星；`character_trial` 同时返回面板、命座后的天赋等级与材料。`character_stats` 与 `character_growth_cost` 都要求 `0..=6` 突破阶段与 `1..=100` 级，阶段越界返回 `LevelOutOfRange`，缺基础属性或阶段数据返回 `MissingField` / `MissingTableEntry`。
- **天赋与命座**：`talent_multipliers` 从 `skillDepots` 读取 1–15 级参数并按标签模板渲染；`P` 表示 ×100 后追加 `%`，`F{n}` 保留 `n` 位小数，`I` 取整。命座采用通用 C3 元素战技 +3、C5 元素爆发 +3 规则（上限 13）；角色专属命座文案不解析，材料只累计到 10 级。
- **武器**：`weapon_stats` 优先按 `attackCurve` / `secondaryCurve` 查命名曲线，缺命名曲线时回退到星级曲线；`weapon_refinement` 返回 1–5 阶精炼效果，`weapon_growth_cost` 汇总 1–90 级经验与突破材料。1–2 星武器的等级上限取自武器经验表。
- **圣遗物**：`artifact_main_stat_tiers(slot, rarity)` 按部位过滤合法主词条并返回该星级实际存在的 0–20 级档位（花朵固定 HP、羽饰固定攻击，沙/杯/冠按游戏词条池）；`artifact_sub_stat_tiers(rarity)` 返回 HP / 攻击 / 防御 / 精通 / 充能 / 暴击率 / 暴击伤害各星级的滚落档位。

属性与档位保持 `f64` 原值，不在中间步骤取整；天赋百分比文本与小数位按标签格式固定，界面可再按展示口径取整。结果顺序由 `BTreeMap` / 声明顺序固定，相同输入始终得到相同输出。

## 版本化文档

两种文档共用同一套封装与校验规则：

| 文档 | `format` | 版本 | 发布资产名 |
| --- | --- | --- | --- |
| 游戏资料包 | `genshin-go-encyclopedia` | 3 | `encyclopedia-v3.json` |
| 游戏数据表 | `genshin-go-game-data` | 2 | `game-data-v2.json` |

游戏数据表 v2 携带七张映射表：`characters`、`skills`、`weapons`、`artifacts`、`mainProps`、`subAffixes`、`materials`。

文档是紧凑 UTF-8 JSON 对象，`checksum` 永远是最后一个成员，值为「除该成员外的全部字节 + 对象结尾 `}`」的小写 SHA-256：

```json
{"format":"genshin-go-encyclopedia","version":3,"gameVersion":"7.2","sourceRevision":"...","generatedAt":"...","characters":[],"checksum":"<64 位小写十六进制>"}
```

加载顺序固定为：

1. raw deflate 解压（`GamePack::from_deflated_bytes`）；
2. 解析 JSON 并校验 `format` / `version`（缺失字段、未知格式、版本不符分别报错）；
3. 重算末尾 SHA-256 并与文档记录比较。

序列化使用 `to_bytes` / `to_deflated_bytes`，解析使用 `from_bytes` / `from_deflated_bytes`，两者都返回 `Result<_, DataError>`。需要证明「明文与 `.deflate` 逐字节往返」的发布校验使用 `deflate_document` / `inflate_document`，它们复用同一 raw deflate 与 32 MiB 上限。

## 错误模型

`DataError` 全部变体均为具体类型，可被上层 `match`，不使用 `Box<dyn Error>`：

- `InvalidDeflate` / `Compression`：raw deflate 坏流或压缩失败；
- `InvalidJson` / `MissingField`：解析失败与必填字段缺失；
- `MissingChecksum` / `MalformedChecksum` / `ChecksumMismatch`：末尾校验和的缺失、格式与失配；
- `FormatMismatch` / `UnsupportedVersion`：文档格式或版本不符；
- `UnknownEnumValue`：封闭枚举收到未知值（或别名不在已加载目录中），不静默回退默认值；
- `DuplicateInternalId` / `DuplicateGoodKey` / `DuplicateStageId`：同类实体内部 ID、GOOD 键或成就阶段 ID 重复，索引拒绝构建；
- `DocumentTooLarge`：文档超过 32 MiB 上限。

## 键与索引

`keys` 中的 `CharacterKey`、`WeaponKey`、`ArtifactSetKey`、`MaterialKey` 是 GOOD 开放键：解析校验 PascalCase ASCII 形状，新增版本成员无需改动 crate；`GameDataIndex::resolve_*_key` 再按已加载目录校验别名，未知值返回 `DataError::UnknownEnumValue`。`SlotKey` 与 `StatKey` 是封闭枚举，未知成员在解析时直接报错。`InternalId` 是每类实体的稳定主键，GOOD 键只作为别名。

`index::GameDataIndex::build` 只接收 `IndexSource`（普通实体记录集合），不耦合容器格式，构建一次后可查询：

- 角色、武器、圣遗物套装、材料的 GOOD 键 ↔ 分类内内部 ID（`BTreeMap`，`O(log n)`）；角色的额外 GOOD 别名（旅行者 7 个元素键）通过 `CharacterRecord::aliases` 映射到同一内部 ID，反向查询仍返回规范键；
- 成就阶段 ID → 成就及反向阶段集合（`O(log n)`）；
- 材料 → 消耗它的角色/武器/天赋（`O(log n)`）；
- 面向玩家的自然中文跨类搜索（`O(log n + 命中数)`）：仅保留汉字后建立后缀索引，角色名、技能名、命座名、武器/圣遗物/材料/成就名称都可命中；GOOD 键与内部 ID 为 ASCII，天然不会成为搜索关键词。

## 验证

```powershell
cargo check -p genshin-data
cargo clippy -p genshin-data --all-targets -- -D warnings
cargo test -p genshin-data
```

单元测试覆盖两种容器的明文与 raw deflate 往返，以及版本不符、SHA 失配、坏 deflate、缺必填字段、格式不符、未知格式、checksum 缺失或格式错误等失败分支；键与索引测试覆盖未知枚举值、双向索引、重复键/ID、成就阶段、材料反查、中文搜索命中与 GOOD 键/内部 ID 不命中。全部使用内存数据，不读磁盘或用户目录。
