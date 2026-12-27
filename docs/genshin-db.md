# 游戏资料包分发

「游戏资料包」是面向展示、检索与业务规则的自托管简体中文原神资料集，由 `genshin-data-gen` 从 `AnimeGameData`、`Snap.Metadata` 与 `genshin-db` 三源离线融合生成。它与专供**内置抓包**协议 ID 翻译的[游戏数据表](game-data.md)严格分离：本资料包不包含抓包所需的底层词条 ID、技能 ID 或 GOOD 导入格式，也不修改 `game-data` 发布通道。

旧版无类型动态树资料包及其 PowerShell 投影、测试与发布脚本已退役；仓库只保留强类型 `encyclopedia-v3` 的生成、打包、校验与发布链路。旧的 `encyclopedia.json` 发布资产仍保留给尚未升级的客户端，新构建不再读取它。

## 文件与范围

- 运行时快照：`assets/encyclopedia-v3.json`（raw deflate 基线 `assets/encyclopedia-v3.json.deflate`）。编译期内嵌为首次完全离线启动的基线，运行期由 `crates/core/src/encyclopedia.rs` 解析为 `genshin_data::entities::EntityCatalog` 强类型目录。
- 许可声明：`assets/encyclopedia-LICENSE.txt`（上游 genshin-db 的 MIT 许可与成就版本数据声明）。
- GitHub 发布资产：`https://github.com/IannTao/genshin-go/releases/download/genshin-db/encyclopedia-v3.json`（附 `encyclopedia-v3.json.deflate`）。固定标签 `genshin-db`，每次更新覆盖同名版本化资产；旧 `encyclopedia.json` 不覆盖、不删除，继续留给历史构建。
- 运行时缓存：`<应用数据目录>/encyclopedia-v3.json`（带 `fetchedAt` 的独立缓存；加载、24 小时 TTL 与免重启原子更新由 `crates/core/src/encyclopedia.rs` 实现）。
- 生成、打包、仓库结构与校验门禁见 [genshin-data-repository.md](genshin-data-repository.md)。
- 生成物约束：`assets/encyclopedia-v3.json(.deflate)` 与 `assets/official-icon-overrides.json` 只能由 `genshin-data-gen` / `scripts/refresh-official-icon-overrides.mjs` 等生成流程产出，不得直接手改补齐；`scripts/check-static.ps1` 会自动运行 `scripts/verify-generated-assets.mjs` 校验字节、checksum、官方信任主机与内容字段。UI/页面票未获授权不得修改这些共享资产或 `crates/genshin-data-gen`，需走独立前置/数据票（见 [parallel-development-playbook.md](agents/parallel-development-playbook.md)）。

## 运行时

加载顺序：

1. `GENSHIN_GO_ENCYCLOPEDIA` 指定的本地强类型资料包；
2. `<应用数据目录>/encyclopedia-v3.json` 中通过校验的缓存；
3. 编译期内嵌的 `assets/encyclopedia-v3.json.deflate` 基线。

每次成功更新先校验 format/version、末尾 SHA-256、`EntityCatalog::validate`、各分类最低条目数与 `growthTable`，然后原子替换缓存与内存快照；下载失败、坏包或超时保留旧缓存。缓存缺失、超过 24 小时 TTL 或 `fetchedAt` 位于未来时，调用方可在后台执行 `Encyclopedia::refresh()`（手动检查更新走同一入口）。下载地址由 `GENSHIN_GO_ENCYCLOPEDIA_URL` 覆盖，默认指向 `genshin-db` Release 的版本化资产。

运行时快照提供三类接口：面向玩家的自然中文检索（仅索引中文名称、称号、标签、来源与效果文案，不索引 GOOD 键、内部 ID 或 slug）；面向业务模块的静默反查（GOOD 键、分类内内部 ID 与成就阶段 ID，未知键返回 `None` 由调用方原样回退）；角色 1–100 级成长与天赋倍率、武器 1–90 级与精炼、敌人元素抗性、材料反查以及 `growth` 养成规则。成就管理、养成计划与其他消费端直接消费这些接口。

## 图片缓存

`crates/workbench/src/image_cache.rs` 为游戏资料库与业务模块的头像/图标提供按需加载与独立磁盘缓存（已接入游戏资料库列表与搜索结果、已拥有角色列表与详情、祈愿分析进度/明细行与背包仓库卡片，「系统设置 → 资料库」提供已用空间、上限与清理控制）：

- 仅接受 `https` 且主机属于 `mihoyo.com`、`hoyoverse.com`、`hoyolab.com`、`yuanshen.com` 及其子域的地址；重定向直接视为失败。未设置 `GENSHIN_GO_IMAGE_CACHE_ORIGIN` 时使用该生产白名单；设置为 `http(s)://127.0.0.1:端口`（或 `localhost` / `::1`）时改为只允许该回环源；设置为空、`off`、`none` 或无效值时完全禁用图片请求，供离线测试静默回退占位图标。
- 成功响应需通过 PNG/JPEG/GIF/WebP 容器与尺寸校验，随后写入 `<应用数据目录>/image-cache/objects/`；`<应用数据目录>/image-cache/index.json` 记录来源 URL、字节数与最近访问时间，重复访问直接命中磁盘缓存。
- 资料包中的 `iconUrl` 优先；缺失时，共享图标解析 `crates/workbench/src/item_icon.rs` 按强类型 `iconName` 推导官方 game-record CDN 地址——角色使用 `https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/<iconName>.png`，武器、圣遗物与材料使用 `https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/<iconName>.png`。圣遗物单件图标按 `UI_RelicIcon_<setId>_<slot>` 推导（花 `4`、羽 `2`、沙 `5`、杯 `1`、冠 `3`；若数据包提供 `flowerIconUrl` 等单件字段则优先使用）。推导仅接受字母、数字与下划线组成的资源名，未映射分类或非法名称继续回退占位图标。
- game-record CDN 的素材大约停留在 3.7 版本（4.0 起角色、武器、圣遗物与部分材料返回 404）。对这些缺失资产，`assets/official-icon-overrides.json` 按 GOOD 键提供官方 HoYoWiki（`wiki.hoyolab.com` 的 `sg-wiki-api.hoyolab.com` 人物志/装备图鉴/物产志/生物志条目）图标地址；这些地址只落在既有白名单内的 `hoyoverse.com`（`upload-static` / `act-webstatic` / `act-upload`）与 `hoyolab.com`（`bbs`）子域，没有放宽白名单。覆盖表只保存缺失项；较旧资产仍优先使用 game-record CDN。`scripts/refresh-official-icon-overrides.mjs` 可重新生成并核对映射，回归测试验证键均存在、地址均为白名单 HTTPS 图片、旧 CDN 可用项不改变，以及 4.0+ 角色/武器/圣遗物单件/材料（含不同品质料理）解析正确。该脚本在每日 `update-game-data` 流程中自动运行：仅新增缺失项或更新经 `HEAD` 实测 `200 image/*` 的新地址；刷新失败或单条暂未命中时保留既有已验证覆盖项，并输出明确的失败原因与缺口统计。
- 覆盖表位于 `crates/workbench/src/item_icon.rs` 的编译期内嵌资源（`include_str!("../../../assets/official-icon-overrides.json")`），随应用构建与安装包分发；`genshin-db` 资料包 Release 同时发布同名 `official-icon-overrides.json` 版本化资产供分发与核对，在线自动更新仍只拉取 `encyclopedia-v3.json` 及其 deflate 基线以保持既有热更新协议；已安装的旧客户端需升级应用版本获得新覆盖表（不改变既有版本号规则）。
- 已记录但官方两处 CDN 均未收录的条目：7.3 新武器「炎烈狮牙」（`BlazingLionfang`，HoYoWiki 尚未收录）；3 个剧情武器「一心传」名刀（`UI_EquipIcon_Sword_Youtou*`）；祭火/祭水/祭雷/祭冰/祭风系列仅冠部的 4 件缺失槽位与 2 套未上线套装（`GlacierAndSnowfield`、`PrayersToTheFirmament`）；以及非背包类材料条目（名片、七圣召唤卡面、头像框、摆设图纸、合成测试/任务/活动代币与部分尚未收录的消耗品/食谱等，约 4800 个键）保持占位并记录日志，不影响可持有物品。材料中 10 条上游 `iconName` 为空的条目同样保持占位。7.3 新增的 `Anastasya`、`Danica`、`TorrentsOfSpring`、`Silverdawn`、`EpochalAdvent`、`EmpyreanSojourn` 及 HoYoWiki 已收录的新材料均已写入覆盖表。
- 容量上限支持 `128 MB / 256 MB（默认）/ 512 MB / 1 GB`，随索引持久化。写入或调低上限导致超限时按最近访问时间淘汰最久未访问的图片，直到总占用回到上限以内。
- 非白名单、非 HTTPS、网络错误、超时、非图片或损坏响应、缓存写入失败时回退固定尺寸的中性 Lucide/内置 SVG 占位图标，并在应用日志记录图片地址与失败原因；加载中与离线缓存命中分别显示占位与磁盘缓存图片，不阻塞界面或改变卡片/行高。

## 生成

输入是三个上游检出目录与可选的观测枢离线快照，完整参数见 [genshin-data-repository.md](genshin-data-repository.md)：

```powershell
cargo run --release -p genshin-data-gen -- build `
    --anime-game-data <AnimeGameData> `
    --snap-metadata <Snap.Metadata> `
    --genshin-db <genshin-db> `
    --output <数据仓库目录> `
    --game-version 7.2 `
    [--observation-snapshot <snapshot.json>] `
    [--generated-at 2026-01-01T00:00:00Z] `
    [--overwrite]

cargo run --release -p genshin-data-gen -- pack `
    --repository <数据仓库目录> `
    --output dist `
    --overwrite

cargo run --release -p genshin-data-gen -- verify `
    --repository <数据仓库目录> `
    --dist dist `
    --release-minimums
```

`dist/` 中的 `encyclopedia-v3.json` 与 `encyclopedia-v3.json.deflate` 复制到 `assets/` 后提交；`game-data-v2.json` 及其 deflate 同样提交。`pack` 生成的四个产物不再需要额外的 PowerShell 压缩步骤。

上游 AnimeGameData、Snap.Metadata 与 genshin-db 的每日自动检查、`assets/` 提交与版本化 Release 资产发布由 `.github/workflows/update-game-data.yml`（每天 18:00 Asia/Shanghai，含手动触发）与 `scripts/update-game-data.ps1` 负责：上游有更新时生成并提交四个数据产物后自动调用 `scripts/refresh-official-icon-overrides.mjs` 刷新 `assets/official-icon-overrides.json` 并随数据提交一并推送；上游无更新时也尝试每日刷新覆盖表，仅在有变化时创建 `chore(data): 刷新官方图标覆盖表` 提交。刷新失败、缺少 Node.js 或个别条目暂未命中只输出明确告警并保留现有已验证覆盖项，不会让每日任务硬失败。规则与手动触发方式见 [genshin-data-repository.md](genshin-data-repository.md)。

## 发布（当前 v3）

`genshin-db` 是一个固定标签的 GitHub Release；当前运行时资料包按 `tag = genshin-db`、`asset = encyclopedia-v3.json`（及 `.deflate`）发布，并同时发布 `official-icon-overrides.json` 覆盖表资产。旧 `encyclopedia.json` 保留。发布脚本先调用生成器复验整套打包产物，再上传版本化资产（覆盖表优先取 `-Dist` 内文件，缺失时回退仓库 `assets/official-icon-overrides.json`）：

```powershell
pwsh -NoProfile -File ./scripts/publish-encyclopedia-v3.ps1 -Dist dist          # 只读预览
pwsh -NoProfile -File ./scripts/publish-encyclopedia-v3.ps1 -Dist dist -Apply   # 上传并回读 SHA-256
```

脚本会运行 `genshin-data-gen verify --dist dist --release-minimums`，覆盖 `encyclopedia-v3.json`、`encyclopedia-v3.json.deflate` 与 `official-icon-overrides.json`，并断言发布前已有的资产在发布后仍全部存在（包括旧版 `encyclopedia.json`）。标签不存在时脚本会创建发布；下载地址在标签或资产缺失时稳定返回 404，因此每次改动基线后都必须执行发布步骤。每日更新工作流在推送 `assets/` 后或核对发现 Release 资产缺失/与 `assets/` SHA-256 不一致（含 `.deflate` 或覆盖表缺失/不一致）时，会自动以 `-Dist <暂存目录> -Apply` 调用本脚本补齐；已一致时日志输出“无需发布”且不重复上传。自动发布失败会非零中止并给出恢复指引，也可按上述手工命令补发（详见 [genshin-data-repository.md](genshin-data-repository.md)）。

发布后依次核对：

```powershell
gh release view genshin-db --repo IannTao/genshin-go --json assets
cargo test --locked --lib published_release_asset -- --ignored  # 真实网络拉取并走生产校验
```

第二条命令从发布地址下载资料包，断言 HTTP 成功、大小上限、格式、`EntityCatalog` 校验、分类最低条目数与末尾校验和全部通过，并把已生效的来源切到 `在线更新`。该测试默认被忽略（不参与离线全量检查），发布后手动运行。该流程不会创建、读取或修改 `game-data` 发布。

`.github/workflows/nightly.yml` 的 `verify-data-packs` 任务每晚下载 `encyclopedia-v3.json`、`game-data-v2.json` 及其 deflate 基线，调用 `genshin-data-gen verify --dist ... --release-minimums` 复验，并确认旧版 `encyclopedia.json`、`game-data.json` 资产仍可访问；标签或资产缺失时 CI 直接失败。

## 测试接缝

- `GENSHIN_GO_ENCYCLOPEDIA`：运行时离线覆盖路径；命中后不访问网络。隔离夹具测试前注入仓库基线，并在结束时还原原值。
- `GENSHIN_GO_ENCYCLOPEDIA_URL`：运行时下载地址覆盖。根组件测试指向 `scripts/check-windows.ps1` 启动的临时 `127.0.0.1` 回环 HTTP 夹具，按「有效包（7.3）→ 坏包 → HTTP 504 超时」验证手动检查更新的原子刷新与失败回退；真实 HTTP 下载路径同样由 `encyclopedia::tests` 的本地回环 HTTP 夹具覆盖。
- `GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH`：启动自动检查的环境变量覆盖，优先级高于「系统设置 → 资料库」的「资料包自动检查」；设置为 `off`（或 `0` / `false`）时跳过启动时的后台检查更新。
- `GENSHIN_GO_IMAGE_CACHE_ORIGIN`：图片加载源覆盖。设置为回环源时只允许该源；设置为空、`off`、`none` 或无效值时禁用图片请求并回退内置 SVG 占位图标；未设置时使用生产 HTTPS 白名单。
- 「系统设置 → 资料库」的手动检查更新与启动后台更新共用 `Encyclopedia::refresh()`；「重置资料包缓存」先重命名缓存再删除，失败回滚原缓存，成功则回退内置资料包，不触碰数据库、图片缓存与其他设置。
- `scripts/refresh-official-icon-overrides.mjs` 从官方 HoYoWiki 列表/页面与 game-record CDN HEAD 检查重新生成 `assets/official-icon-overrides.json`（上游更新后由 `update-game-data.ps1` 自动调用，也可手动运行；安全合并并探测新地址，失败保留既有验证项）；产物键为 GOOD 键，圣遗物单件键为 `<setKey>:<slot>`。`update-game-data.ps1 -SelfTest` 覆盖该刷新失败不中止日更的告警分支。
- 生成器侧 `cargo test -p genshin-data-gen` 覆盖 `build → pack → verify` 离线夹具端到端、二次构建零 diff、哈希篡改、最低条目数与 deflate 逐字节往返。
- `crates/core/src/encyclopedia.rs` 的单元测试覆盖缓存 TTL、成功原子替换、网络/校验失败保持旧缓存、覆盖路径离线、中文检索与静默反查、角色/武器成长与精炼、天赋倍率与 `growth` 养成规则。
