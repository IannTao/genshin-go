# 游戏资料包分发

「游戏资料包」是面向展示、检索与业务规则的自托管简体中文原神资料集，来源为 MIT 许可的 [`theBowja/genshin-db`](https://github.com/theBowja/genshin-db)（`main`）。它与专供**内置抓包**协议 ID 翻译的[游戏数据表](game-data.md)严格分离：本资料包不包含抓包所需的底层词条 ID、技能 ID 或 GOOD 导入格式，也不修改 `game-data` 发布通道。

## 文件与范围

- 运行时快照：`assets/encyclopedia-v3.json`（raw deflate 基线 `assets/encyclopedia-v3.json.deflate`）。编译期内嵌为首次完全离线启动的基线，运行期由 `crates/core/src/encyclopedia.rs` 解析为 `genshin_data::entities::EntityCatalog` 强类型目录。
- 许可声明：`assets/encyclopedia-LICENSE.txt`（上游 genshin-db 的 MIT 许可与成就版本数据声明）。
- GitHub 发布资产：`https://github.com/IannTao/genshin-go/releases/download/genshin-db/encyclopedia-v3.json`（附 `encyclopedia-v3.json.deflate`）。固定标签 `genshin-db`，每次更新覆盖同名资产；旧 `encyclopedia.json` 保留给仍读取动态树的历史构建。
- 运行时缓存：`<应用数据目录>/encyclopedia-v3.json`（带 `fetchedAt` 的独立缓存；加载、24 小时 TTL 与免重启原子更新由 `crates/core/src/encyclopedia.rs` 实现）。

下文保留旧 v2 投影说明供历史构建与旧资产维护参考；当前运行时与游戏资料库已切换到 `encyclopedia-v3`，生成与打包流程见 [genshin-data-repository.md](genshin-data-repository.md)。

## 当前 v3 运行时

加载顺序与旧通道一致：

1. `GENSHIN_GO_ENCYCLOPEDIA` 指定的本地强类型资料包；
2. `<应用数据目录>/encyclopedia-v3.json` 中通过校验的缓存；
3. 编译期内嵌的 `assets/encyclopedia-v3.json.deflate` 基线。

每次成功更新先校验 format/version、末尾 SHA-256、`EntityCatalog::validate`、各分类最低条目数与 `growthTable`，然后原子替换缓存与内存快照；下载失败、坏包或超时保留旧缓存。发布 v3 资产：

```powershell
cargo run --release -p genshin-data-gen -- pack --repository <数据仓库> --output dist
pwsh -NoProfile -File ./scripts/publish-encyclopedia-v3.ps1 `
    -Path dist/encyclopedia-v3.json -Apply
```

脚本会同时上传 `.deflate`、回读 SHA-256，并保留旧 `encyclopedia.json`。

## 旧 v2 投影范围

| 分类 | 内容 | 最低条目数 |
| --- | --- | --- |
| `characters` | 角色档案、属性类型、突破材料 | 100 |
| `talents` | 普通攻击/战技/爆发/固有天赋、倍率标签、升级材料 | 100 |
| `constellations` | 1–6 层命座名称与效果 | 100 |
| `weapons` | 武器档案、精炼 1–5 效果、突破材料 | 200 |
| `artifacts` | 套装 2/4 件效果与部位说明 | 50 |
| `materials` | 材料类别、来源、秘境开放日与掉落秘境 | 700 |
| `domains` | 秘境档案、开放日、奖励预览与敌人列表 | 200 |
| `enemies` | 敌人档案、调查说明与掉落预览 | 250 |
| `achievements` | 成就名称、阶段、原石奖励、隐藏标记与版本（按阶段展开） | 1200 |
| `achievementgroups` | 成就合辑与合辑奖励 | 50 |
| `foods` | 食物效果、三种品质与配方 | 300 |
| `crafts` | 合成配方、摩拉消耗与替代配方 | 200 |

不投影 `namecards`、`outfits`、`windgliders`、`animals`、`geographies`、`adventureranks`、`elements`、`rarity`、七圣召唤等范围外分类，也不写入任何二进制位图或图片 URL。

## 文档结构

顶层字段：

| 字段 | 说明 |
| --- | --- |
| `format` | 固定为 `genshin-go-encyclopedia` |
| `version` | 资料包格式版本，当前为 `2` |
| `gameVersion` | 对应游戏版本，例如 `7.2` |
| `sourceRevision` | 上游 genshin-db 提交 SHA |
| `generatedAt` | 生成时间（RFC 3339，UTC） |
| `counts` | 12 类目录的实际条目数 |
| `checksum` | 文档内容 SHA-256（见下文） |
| 12 个分类数组 | 按文件名 slug 排序的投影条目 |
| `stats` | 角色/武器/天赋/敌人的基础属性、突破成长与敌人抗性 |
| `curves` | 角色/武器/敌人的等级成长曲线 |
| `growth` | 角色/武器养成规则：经验曲线、角色与武器条目、突破与天赋消耗引用 |

每个条目都保留 `slug`（上游文件名）、`id`（内部 ID；成就另含 `ids` 数组）与 `version`。需要与背包、养成或祈愿记录静默关联的条目（角色、武器、圣遗物套装与材料）额外保留 `goodKey`；该字段仅供底层反查，不在界面或搜索中暴露。`goodKey` 由英文名生成，材料优先复用既有 GOOD 键映射；空与荧均映射为 `Traveler`，以保持与 GOOD 导出兼容。成就通过 `ids` 关联，并额外提供归一化的 `hidden` 与 `reward`，同时保留上游隐藏标记语义。投影时成就按阶段展开为独立条目：每条保留 `category`（成就合辑 ID）、`title`、`description`、`reward`、`hidden` 与 `stage.first_id/number/target`，并将说明中的 `{param0}` 替换为该阶段目标值，与既有成就目录的条目一一对应；同一成就的多条条目共享 `ids`、`slug`、`achievementGroupName`、`sortOrder` 与 `stages`。

`growth` 由投影脚本合并上游角色/武器基础数据与固定经验曲线生成：`characterExperience` 与 `weaponExperience` 提供 1–90 级经验曲线（1–2 星武器到 70 级），`characters` 与 `weapons` 只保留内部 ID、名称、星级、`wonderland` / `questLevels` 标记及对应的角色与天赋 slug。运行时据此从 `characters`、`talents`、`weapons` 条目的 `costs` 重组突破与天赋消耗，不再读取旧的养成 JSON；旅行者按元素形态复用 `aether` 突破材料与 `traveler*` 天赋材料，奇偶与任务武器分别通过 `wonderland`、`questLevels` 标记处理。

### 版本兜底

各类条目优先使用上游 `src/data/version/<分类>.json` 中的版本号。上游缺失时，成就按 `ids` 查询仓库既有 `assets/achievement-catalog-zh-cn.json` 的版本映射补齐；仍未找到时保留空字符串并在生成时输出警告，不伪造版本。

### 校验和

`checksum` 是文件 UTF-8 字节中**移除末尾 `,"checksum":"<64 位小写十六进制>"` 成员后**的 SHA-256。生成脚本总是把 `checksum` 放在最后一个成员；发布预览与运行时校验都按同一规则重算。发布预览另外输出整份文件的 SHA-256，便于人工核对。

## 运行时加载与更新

启动器根组件会打开 `crates/core/src/encyclopedia.rs`，同步选择一份立即可用的快照；需要更新时由后台任务下载，网络更新永不阻塞首屏：

1. `GENSHIN_GO_ENCYCLOPEDIA` 指向的本地资料包（离线测试与排查；命中后不再联网）。
2. `<应用数据目录>/encyclopedia.json` 中通过完整校验的缓存。
3. 编译期内嵌的 `assets/encyclopedia.json` 基线。

缓存缺失、超过 24 小时 TTL 或 `fetchedAt` 位于未来时，调用方可在后台执行 `Encyclopedia::refresh()`（手动检查更新走同一入口）。下载地址由 `GENSHIN_GO_ENCYCLOPEDIA_URL` 覆盖，默认指向 `genshin-db` Release 资产。新资料包只有在以下全部通过后才会生效：

- 文件大小不超过 16 MiB，且末尾校验和与内容 SHA-256 一致；
- `format`、`version`、`gameVersion`、`sourceRevision`、`generatedAt` 完整；
- `counts` 与 12 类实际条目数一致，且每类达到最低条目阈值；
- 条目均带 `slug`、名称与内部 ID，角色/武器/天赋属性与成长曲线存在；
- `growth` 提供完整的角色/武器经验曲线、养成角色与武器条目；

校验通过后先写临时文件并原子替换缓存，再原子切换内存快照；界面无需重启即可读取新快照。网络超时、HTTP 异常、坏包、校验和不符或任意分类低于阈值时整份新包被拒绝，旧缓存字节与当前快照保持不变，`Status` 记录可读中文告警供「系统设置 → 资料库」展示。`Status` 同时提供当前版本、缓存下载时间、上次检查时间与更新中状态。

运行时快照还提供三类接口：面向玩家的自然中文检索（仅索引中文名称、称号、标签、来源与效果文案，不索引 GOOD 键、内部 ID 或 slug）；面向业务模块的静默反查（GOOD 键、分类内内部 ID 与成就阶段 ID，未知键返回 `None` 由调用方原样回退）；角色 1–90 级 / 0–6 阶突破属性与天赋 1–15 级倍率、武器 1–90 级 / 0–6 阶突破属性与 1–5 阶精炼试算、敌人元素抗性、材料对应的适用角色/武器反查以及 `growth` 养成规则。成就管理与养成计划直接消费这些接口，不再保留独立成就目录或养成静态 JSON 的运行时读取路径。

## 图片缓存

`crates/workbench/src/image_cache.rs` 为游戏资料库与业务模块的头像/图标提供按需加载与独立磁盘缓存（已接入游戏资料库列表与搜索结果，「系统设置 → 资料库」提供已用空间、上限与清理控制）：

- 仅接受 `https` 且主机属于 `mihoyo.com`、`hoyoverse.com`、`hoyolab.com`、`yuanshen.com` 及其子域的地址；重定向直接视为失败。未设置 `GENSHIN_GO_IMAGE_CACHE_ORIGIN` 时使用该生产白名单；设置为 `http(s)://127.0.0.1:端口`（或 `localhost` / `::1`）时改为只允许该回环源；设置为空、`off`、`none` 或无效值时完全禁用图片请求，供离线测试静默回退占位图标。
- 成功响应需通过 PNG/JPEG/GIF/WebP 容器与尺寸校验，随后写入 `<应用数据目录>/image-cache/objects/`；`<应用数据目录>/image-cache/index.json` 记录来源 URL、字节数与最近访问时间，重复访问直接命中磁盘缓存。
- 容量上限支持 `128 MB / 256 MB（默认）/ 512 MB / 1 GB`，随索引持久化。写入或调低上限导致超限时按最近访问时间淘汰最久未访问的图片，直到总占用回到上限以内。
- `used_bytes()` 与 `limit()` 提供已用空间与当前上限，`set_limit()` 持久化新上限，`clear()` 删除全部缓存图片并归零统计。
- 非白名单、非 HTTPS、网络错误、超时、非图片或损坏响应、缓存写入失败时均静默返回按元素/稀有度/类别生成的内置 SVG 占位图标，不向界面输出缓存或加载机制文案。

## 生成流程

输入是 genshin-db 的完整检出目录（需包含 `src/data/ChineseSimplified`、`src/data/stats`、`src/data/curve`、`src/data/version`；GOOD 键推导还需要 `src/data/English` 中对应条目）：

```powershell
pwsh -NoProfile -File ./scripts/build-encyclopedia.ps1 `
    -SourcePath ../genshin-db `
    -OutputPath assets/encyclopedia.json `
    -GameVersion 7.2
```

`-SourceRevision` 默认取上游 `git rev-parse HEAD`，也可显式指定；`-GeneratedAt` 可固定生成时间以便复现。脚本会：

1. 按分类目录与文件名排序，裁剪故事、CV、图片 URL、富文本原始字段与 GOOD 别名。
2. 保留内部 ID、GOOD 键、版本号、突破/天赋/合成材料与秘境开放日。
3. 合并 `stats`、`curves` 与版本映射，处理成就版本兜底。
4. 校验格式、元数据、计数与分类非空后，以 UTF-8 无 BOM 写出紧凑 JSON，并在末尾追加内容校验和。

每次提交前运行：

```powershell
pwsh -NoProfile -File ./scripts/test-encyclopedia.ps1
```

该离线测试使用 `tests/data/genshin-db-min/` 的最小裁剪夹具，断言 12 类字段、计数、成就版本兜底、校验和、发布预览与 `-Apply` 上传参数；同时校验仓库内基线 `assets/encyclopedia.json` 能通过生产最低条目数。`scripts/check-windows.ps1` 已包含该测试。

## 发布（当前 v3）

`genshin-db` 是一个固定标签的 GitHub Release；当前运行时资料包按 `tag = genshin-db`、`asset = encyclopedia-v3.json`（及 `.deflate`）发布，旧 `encyclopedia.json` 保留。标签不存在时下载地址会稳定返回 404，因此每次改动基线后都必须执行发布步骤：

```powershell
pwsh -NoProfile -File ./scripts/publish-encyclopedia-v3.ps1 -Path <dist>/encyclopedia-v3.json          # 只读预览：格式、version、末尾校验和、文件 SHA256
pwsh -NoProfile -File ./scripts/publish-encyclopedia-v3.ps1 -Path <dist>/encyclopedia-v3.json -Apply   # 上传 JSON 与 deflate 并回读 SHA-256
```

发布后依次核对：

```powershell
gh release view genshin-db --repo IannTao/genshin-go --json assets
cargo test --locked --lib published_release_asset -- --ignored  # 真实网络拉取并走生产校验
```

第二条命令从发布地址下载资料包，断言 HTTP 成功、大小上限、格式、`EntityCatalog` 校验、分类最低条目数与末尾校验和全部通过，并把已生效的来源切到 `在线更新`。该测试默认被忽略（不参与离线全量检查），发布后手动运行。该流程不会创建、读取或修改 `game-data` 发布。

## 旧 v2 发布与更新

旧动态树资料包仍可用 `publish-encyclopedia.ps1` 维护 `encyclopedia.json`：

```powershell
pwsh -NoProfile -File ./scripts/publish-encyclopedia.ps1 -Apply
```

旧流程不创建、读取或修改 `game-data` 发布。

## 旧 v2 更新数据

1. 检出新版 [`theBowja/genshin-db`](https://github.com/theBowja/genshin-db)，按需修改 `-GameVersion` / `-SourceRevision`。
2. 用「生成流程」重写 `assets/encyclopedia.json`，运行 `./scripts/test-encyclopedia.ps1` 与全量 `./scripts/check-windows.ps1`。
3. 运行 `publish-encyclopedia.ps1 -Apply` 覆盖 `genshin-db` 的同名资产；已有客户端在 24 小时 TTL 后或手动「检查更新」时自动拿到新包，无需发版。

`.github/workflows/nightly.yml` 的 `verify-data-packs` 任务每晚下载该资产并复用 `scripts/encyclopedia.ps1` 校验格式、最低条目数与校验和，标签或资产再缺失时会在 CI 直接失败。

## 测试接缝

- `GENSHIN_GO_ENCYCLOPEDIA`：运行时离线覆盖路径；命中后不访问网络。隔离夹具测试前注入仓库基线，并在结束时还原原值。
- `GENSHIN_GO_ENCYCLOPEDIA_URL`：运行时下载地址覆盖。根组件测试指向本地回环 URL；真实 HTTP 下载与成功、坏包、超时路径由 `encyclopedia::tests` 的本地回环 HTTP 夹具覆盖。
- `GENSHIN_GO_ENCYCLOPEDIA_FIXTURE`：逗号分隔的离线更新响应序列（`valid` 返回重标为 7.3 的内置基线，`corrupt` 返回坏包，`timeout` 模拟下载超时，`invalid` 模拟网络失败），供根组件测试按「成功、坏包、超时」验证手动检查更新的原子刷新与失败回退。
- `GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH`：启动自动检查的环境变量覆盖，优先级高于「系统设置 → 资料库」的「资料包自动检查」；设置为 `off`（或 `0` / `false`）时跳过启动时的后台检查更新，供根组件测试手动控制刷新时机，未设置时按设置项决定。
- `GENSHIN_GO_IMAGE_CACHE_ORIGIN`：图片加载源覆盖。设置为回环源时只允许该源；设置为空、`off`、`none` 或无效值时禁用图片请求并回退内置 SVG 占位图标；未设置时使用生产 HTTPS 白名单。
- 「系统设置 → 资料库」的手动检查更新与启动后台更新共用 `Encyclopedia::refresh()`；「资料包自动检查」持久化到 `settings.json` 的 `updates.encyclopedia.auto_check`（默认开启），关闭后不影响手动检查与已有缓存；「重置资料包缓存」先重命名缓存再删除，失败回滚原缓存，成功则回退内置资料包，不触碰数据库、图片缓存与其他设置。缓存上限切换与「清理图片缓存」分别调用 `ImageCache::set_limit()` / `clear()`，上限随 `<应用数据目录>/image-cache/index.json` 持久化。
- `scripts/test-encyclopedia.ps1` 不访问网络，使用仓库内夹具与基线副本验证投影和发布脚本。
- `crates/core/src/encyclopedia.rs` 的单元测试覆盖缓存 TTL、成功原子替换、网络/校验失败保持旧缓存、覆盖路径离线、中文检索与静默反查、角色/武器成长与精炼、天赋倍率与 `growth` 养成规则；成就管理改为从资料包构建合辑、版本、原石与隐藏元数据，并保留目录外成就。
