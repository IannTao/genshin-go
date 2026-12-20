# #242 已拥有角色 / 祈愿分析 / 背包仓库官方图片验证记录

## 根因

- 资料库 v3 的 `iconUrl` 全为空；`#225/#236` 只让资料库按 `iconName` 推导 `upload-os-bbs.mihoyo.com` game-record CDN 地址，没有接入已拥有角色、祈愿分析和背包仓库。
- 这三个页面原来分别使用纯文本/中性 Lucide 图标槽（背包 `kind_icon`、祈愿 `wish_item_icon`/`item_icon_slot`、角色卡片无头像），没有把物品条目解析为 `EntryRef` 后交给 `ImageCache`。
- game-record CDN 的素材大约停在 3.7：实测 123 名角色缺 56 名（含种子夹具中的芙宁娜）、256 把武器缺 101 把（含静水流涌之辉）、325 个圣遗物槽位缺 110 个（含黄金剧团羽）、10663 条有 `iconName` 的材料缺 8281 条。

## 改动

- 新增 `crates/workbench/src/item_icon.rs`：统一角色/武器/圣遗物套装与单件/材料图标解析（显式 `iconUrl` 优先、游戏资料 CDN 推导、GOOD 键/内部 ID/中文与英文名称规范化匹配、圣遗物 `UI_RelicIcon_<setId>_<slot>` 槽位推导、女旅行者 `PlayerGirl`），并提供三页共用的固定尺寸异步图片槽（加载中/失败/离线回退中性 Lucide 占位）。
- 新增 `assets/official-icon-overrides.json`：只为 game-record CDN 缺失的资产提供官方 HoYoWiki 图标地址（角色 56、武器 98、圣遗物套装/单件 108、材料 3481）。全部落在既有白名单内域名（`upload-static.hoyoverse.com`、`act-webstatic.hoyoverse.com`、`act-upload.hoyoverse.com`、`bbs.hoyolab.com`），未放宽域名白名单；旧资产继续优先使用 game-record CDN。生成器为 `scripts/refresh-official-icon-overrides.mjs`。
- `image_cache.rs`：失败/非白名单/写入失败记录日志；同一 URL 并发加载时在写盘前复查缓存并串行化对象写入，避免 Windows 上重复替换正在被解码读取的文件导致偶发占位。
- 已拥有角色：列表卡片头像、详情头像与当前圣遗物槽位图标；祈愿分析：卡池进度行（5/4 星）和抽卡明细行图标；背包仓库：武器、圣遗物单件（按部位）、材料卡片图标。材料也支持 GOOD 数字回退键、本地化名称和英文名归一化。

## 隔离实测与截图证据

使用隔离数据目录 `C:\Users\tyc\AppData\Local\Temp\opencode\gg-issue242-evidence`（`GENSHIN_GO_DATA_DIR` 与 `APPDATA` 隔离，`seed_ui_fixture` 种子数据，`GENSHIN_GO_IMAGE_CACHE_ORIGIN` 未设置，走生产白名单真实联网，未触碰真实数据目录/游戏/已安装实例）：

- 已拥有角色（芙宁娜、神里绫华、班尼特；芙宁娜走官方 HoYoWiki 覆盖）列表与神里绫华详情（头像 + 冰风迷途的勇士生之花）：[issue-242-profile-wide.png](issue-242-profile-wide.png)、[issue-242-profile-narrow.png](issue-242-profile-narrow.png)、[issue-242-profile-max.png](issue-242-profile-max.png)、[issue-242-profile-detail.png](issue-242-profile-detail.png)
- 祈愿分析（种子 UIGF 11 抽：卡池 5 星进度行 + 展开后的全部 11 条明细行，包含角色/武器/未知类型记录）：[issue-242-wishes-wide.png](issue-242-wishes-wide.png)、[issue-242-wishes-narrow.png](issue-242-wishes-narrow.png)、[issue-242-wishes-max.png](issue-242-wishes-max.png)、[issue-242-wishes-detail.png](issue-242-wishes-detail.png)
- 背包仓库（2 把武器、4 件不同部位/套装的圣遗物、2 种材料）：[issue-242-inventory-weapons.png](issue-242-inventory-weapons.png)、[issue-242-inventory-artifacts.png](issue-242-inventory-artifacts.png)、[issue-242-inventory-materials.png](issue-242-inventory-materials.png)、[issue-242-inventory-materials-narrow.png](issue-242-inventory-materials-narrow.png)、[issue-242-inventory-materials-max.png](issue-242-inventory-materials-max.png)
- 隔离数据目录 `image-cache/index.json` 共 25 条缓存（20 条 game-record + 5 条 HoYoWiki 覆盖；含隐藏挂载的资料库预热），`objects/` 25 个文件全部存在，无缺失文件；实际页面加载无图片失败日志。

## 官方两处均未收录的条目

- 武器 3 条：`PrizedIsshinBlade0/1/2`「一心传」名刀（`UI_EquipIcon_Sword_YoutouEnchanted` / `Shattered`）。
- 圣遗物 20 个槽位：祭火/祭水/祭雷/祭冰/祭风系列在数据中列出但游戏只有冠部的 4 件槽位，以及未上线套装 `GlacierAndSnowfield`、`PrayersToTheFirmament`。
- 材料条目 4810 条（含 10 条上游 `iconName` 为空）：主要是名片、七圣召唤卡面、头像框、摆设图纸、测试/任务/活动代币等非背包条目；可持有常规材料、食材、料理（含不同品质）、鱼类、区域特产、圣遗物/武器培养素材均已由 game-record 或 HoYoWiki 覆盖。
