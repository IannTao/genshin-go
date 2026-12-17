# #225 角色/武器/圣遗物图标没有正确显示验证记录

## 现象复现

使用隔离数据目录 `C:\Users\tyc\AppData\Local\Temp\opencode\gg-repro-225`（`GENSHIN_GO_DATA_DIR` 与 `APPDATA` 均指向临时目录，关闭资料包与更新自动检查，未触碰老板正在运行的 1.0.4 与真实数据目录）启动已安装的 1.0.4（`%LOCALAPPDATA%\Programs\Genshin-Go\Genshin-Go.exe`），经 UIA 进入「游戏资料库」：

- 角色列表 `encyclopedia-tab-characters` / `encyclopedia-card-characters-*`、武器列表 `encyclopedia-tab-weapons` / `encyclopedia-card-weapons-*`、圣遗物列表 `encyclopedia-tab-artifacts` / `encyclopedia-card-artifact-sets-*` 全部显示内置 SVG 占位图（类别字形「角 / 武 / 圣」+ 元素/稀有度角标），没有任何真实图标。
- 角色详情 `encyclopedia-detail-characters-aether` 的档案头像同样是占位图，见 [issue-225-before-characters.png](issue-225-before-characters.png)、[issue-225-before-weapons.png](issue-225-before-weapons.png)、[issue-225-before-artifacts.png](issue-225-before-artifacts.png)。
- UIA 树包含 `encyclopedia-list`、`encyclopedia-card-*`、`encyclopedia-detail-characters-aether` 等节点；隔离数据目录只有 `launcher.sqlite3` 与 `roaming\com.example.genshingo\logs\app.log`，没有生成 `image-cache/` 目录，也没有任何图片下载失败记录；日志仅有占位 SVG 渲染触发的 `usvg::text: Fallback from Arial to DengXian` 警告。
- 当前代码中图片槽位仅位于游戏资料库的卡片、搜索结果与详情页（`crates/workbench/src/encyclopedia/ui.rs` 的 `image_slot`）；养成计划页使用文本列表，没有图片节点。

## 根因与历史结论

- 内置 `assets/encyclopedia-v3.json`（与 `genshin-db` Release 资产大小一致，9184057 字节）包含 14584 个 `iconName`，但对应的 `iconUrl` 全部为 `null`；#142 切换 `encyclopedia-v3` 时 `image_url` 只读取强类型 `iconUrl`，不读取 `iconName`，因此所有条目都直接回退内置 SVG 占位图。
- 占位回退是 #98/#142 设计要求的静默兜底，反而掩盖了资料包没有可用图链的问题；#140 引入的观测枢离线快照并未进入实际发布的 v3 资料包，且其快照地址也不是按 `iconName` 可推导的稳定 CDN 路径。
- #193/#194 把图片下载接入共享有界 HTTP 模块后，生产白名单、15 秒超时、8 MiB 大小限制、`redirect_limit = 0` 与 `cache_key = sha256(url)` 均未改变，不是本次回归原因；禁用图片源或网络失败也不是复现前提（复现时未产生任何图片请求与缓存目录）。
- 官方 game-record CDN 提供可按游戏资源名直接构造的稳定路径：角色 `https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/<iconName>.png`，武器与圣遗物套装 `https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/<iconName>.png`；实测 `UI_AvatarIcon_Ayaka`、`UI_EquipIcon_Sword_Blunt`、`UI_RelicIcon_10001_4` 等均返回官方 PNG。

## 改法

- `crates/workbench/src/encyclopedia/ui.rs`：
  - 保留 `iconUrl` 优先级；当其为空时，按 `iconName` 推导上述官方 HTTPS PNG 地址，仅接受字母、数字与下划线组成的资源名，未映射分类或非法名称仍返回 `None` 走占位回退。
  - 仍然只把构造出的 HTTPS 地址交给既有 `ImageCache` 白名单缓存加载，没有放宽域名白名单，也没有在 UI 中直连其他站点。
- 更新 `docs/genshin-db.md` 记录图标 URL 解析规则。
- 回归测试：
  - `crates/workbench/src/encyclopedia/ui/tests.rs`：断言内置资料包全部角色/武器/圣遗物条目都映射为具体官方 CDN PNG URL；显式 `iconUrl` 优先且非 HTTPS 仍被拒绝；非法 `iconName` 与其他分类继续返回 `None`。
  - `crates/workbench/src/image_cache/tests.rs`：对三类真实官方 URL 断言生产白名单允许加载、`sha256(url)` 缓存 key 与文件名、写入索引、重开缓存后直接命中磁盘。

## 真机验证

使用 worktree debug 构建通过 `scripts/dev-launch.ps1 -DataDir C:\Users\tyc\AppData\Local\Temp\opencode\gg-fix-225 -NoBuild` 启动，经 UIA 进入游戏资料库（关闭资料包自动检查，未设置图片源覆盖，走生产白名单）：

- 角色列表出现真实头像（旅行者、阿贝多、艾尔海森、埃洛伊、安柏、荒泷一斗等），武器列表出现真实武器图标（恶王丸、暗巷猎手、天目影打刀、阿莫斯之弓、学徒笔记、若水等），圣遗物列表出现真实套装图标（冒险家、悠古的磐岩、战狂、冰风迷途的勇士、染血的骑士道、勇士之心等），角色详情档案头像显示旅行者头像；见 [issue-225-after-characters.png](issue-225-after-characters.png)、[issue-225-after-weapons.png](issue-225-after-weapons.png)、[issue-225-after-artifacts.png](issue-225-after-artifacts.png)、[issue-225-after-character-detail.png](issue-225-after-character-detail.png)。
- 官方 game-record CDN 尚未收录的新条目（如爱诺、阿罗夏、赦罪、风起之日等）请求失败后静默回退占位图，验证了兜底仍在生效，不是全部回落占位。
- 隔离数据目录生成 `image-cache/index.json`，首批页面记录 18 条缓存（角色 6、武器 6、圣遗物 6），键为完整官方 URL，对象文件按 URL SHA-256 命名且均为有效 PNG 字节；日志无图片加载错误（仍有占位 SVG 的字体回退警告）。
