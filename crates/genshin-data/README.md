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
| `calc` | 角色 / 武器 / 圣遗物试算与档位查询（扩展位） |

## 实体模型

`entities::EntityCatalog` 是**游戏资料包** v3 的类型化正文，由容器 `GamePack<EntityCatalog>` 负责格式、版本与校验和封装。它覆盖：

- `characters`：角色实体内聚 `skillDepots`。普通角色是 `CharacterDepots::Single`，恰好挂一个 `SkillDepot`；旅行者（空 `10000005` / 荧 `10000007`）是 `CharacterDepots::Traveler`，固定持有 7 个元素技能库。
- 每个 `SkillDepot` 含普攻、战技、爆发（`labels` 模板与 1–15 级 `scaling` 参数）、固有天赋、1–6 层命座和天赋升级材料消耗；角色另含突破材料消耗。
- `weapons`：类型、稀有度、基础攻击、`StatKey` 副属性、1–5 阶精炼被动与突破材料。
- `artifact_sets`：1/2/4 件套效果、可出部位、5 个部位文案与 5 个部位图标。
- `materials`：分类、稀有度、来源、掉落秘境与开放日；`domains`、`enemies`、`achievements`、`achievement_groups`、`foods`、`crafts` 各自保留强类型奖励、敌人、阶段与配方字段。

图标统一使用 `iconName` / `iconUrl`（`Icon`），角色另有 `sideIconName` / `sideIconUrl`，武器另有 `ascensionIconName` / `ascensionIconUrl`，圣遗物另有 `flowerIconName`、`plumeIconName`、`sandsIconName`、`gobletIconName`、`circletIconName` 及对应 `*IconUrl`。

旅行者同时保留三套键：每个元素技能库的 GOOD 键（`TravelerAnemo` 等）、既有本地养成兼容键（`traveler-702` .. `traveler-708`，见 `TravelerGrowthKey`），以及统一配装位置键 `Traveler`（角色主键与 `TravelerDepots::loadout_key`）。`Character::good_key_aliases` 暴露 7 个元素 GOOD 键；`EntityCatalog::to_index_source` 会把它们写入 `CharacterRecord::aliases`，因此 `GameDataIndex::resolve_character_key("TravelerAnemo")` 仍能解析到同一内部 ID。

未知枚举值与非可选字段缺失通过既有 `DataError` 变体报错，不使用静默默认值。`Character::validate` / `EntityCatalog::validate` 额外拒绝元素重复、成长键与元素不匹配、非 `Traveler` 配装键以及非旅行者 ID 冒充旅行者等结构错误。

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

序列化使用 `to_bytes` / `to_deflated_bytes`，解析使用 `from_bytes` / `from_deflated_bytes`，两者都返回 `Result<_, DataError>`。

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
