# 真实出图与 90 角色大账号回归入口（#318）

本页记录 #312/#313 在自动化验收中漏检后的回归门禁：图片必须真实渲染，90 角色大账号必须保持轻量。

## 真实出图契约

- `ImageCache` 的 loopback 模式（`GENSHIN_GO_IMAGE_CACHE_ORIGIN` 或隔离夹具显式覆写）会把**受信官方 HTTPS 图片 URL** 按路径镜像到本地回环源：缓存键仍是原始官方 URL，生产模式仍只允许官方 HTTPS 白名单主机；非受信主机和 `http` 官方地址仍返回 `origin_rejected`。
- 隔离夹具 `crates/workbench/src/fixture/profile_images.rs` 启动本地回环 HTTP 服务，返回真实不透明 PNG，并记录每个 `<status> <path>`；`ProfileHost` 的契约夹具为纳西妲（头像、官方抽卡立绘、3 技能、3 固有天赋、6 命座、武器与五部位圣遗物 override）与安柏（武器/圣遗物 `equip` 路径），直接图标请求覆盖物品 override/equip 路径。
- 角色详情大图（`ProfilePortrait` / `detail().gachaIcon`）只使用官方抽卡立绘：`assets/official-icon-overrides.json` 的 `gacha` 段来自 HoYoWiki 人物志条目页 `header_img_url`，生成脚本逐条校验 HTTPS、受信主机、HTTP 200、`image/*`、PNG/JPEG/WebP 魔数且不等于角色头像；Rust `gacha_icon_url` 不再回落到头像，缺失立绘（如旅行者或未收录角色）返回 `None` 并显示明确占位/缺失状态。`verify-generated-assets.mjs` 与 Rust 测试同时拦截 `gacha` 等于头像的回归。
- 结构化状态保持可区分：未解析引用返回 `missing:unresolved`，回环 404 返回 `failed:not_found`，不可达来源返回 `failed:offline`；失败时 UI 仍显示占位图而不是假成功。

回归入口：

```powershell
# Rust URL 规则 + loopback 真实 PNG 契约（无需外网）
cargo test --locked -p genshin-go-workbench --lib loopback_origin_mirrors_trusted_official_urls_and_keeps_whitelist
cargo test --locked -p genshin-go-workbench --lib loopback_real_image_contract_covers_nahida_icon_kinds_and_overrides

# TSX 契约（隔离数据目录/APPDATA，从 tests/.fixture 运行）
nsh test tsx-profile-images.test.tsx
nsh test tsx-profile-large.test.tsx

# 真实 Windows 窗口契约
nsh test .windows/tsx-profile-images.test.tsx --target windows
nsh test .windows/tsx-profile-large.test.tsx --target windows
```

`./scripts/capture-ui.ps1 -Seeded` 也会启动本地回环图片服务，并对已拥有角色名册与详情断言 `-image` 出现且 `-placeholder` 消失；旧 `tsx-profile.test.tsx` 中依赖离线的角色/规划图标占位断言已改为真实图片断言。

真实联网 200 仍只作为可选手动/ignored 探针（`image_cache::tests::live_probe_official_avatar_through_default_network_path`），不作为必过门禁。

## 90 角色大账号与性能回归

- `crates/workbench/src/profile_fixture_seed.rs` 的 `seed_large_profile` 是唯一大账号夹具来源：90 角色、4 份库存快照、850 件圣遗物、1200 个材料键和 1 套预设。Rust #316 性能测试、TSX `ProfileLargeProbe` 与真实窗口测试共用它。
- `ProfileLargeProbe.tsx` 暴露桥接/SQLite/投影计数：90 卡名册按可见区懒加载（图标请求上限 `< 180`）；点击角色只增加 1 次 detail 投影，`decodes=0`、`connections<=2`、`planner=0`、`rosterCards=0`、`selectMs<300`；返回名册不新增图标请求；隐藏的养成/预设页 `plans=0`、`dashboard=0`，不挂载 90 头像预设条。
- #311 衔接：`accounts::bridge::issue_311_tests::removing_non_active_large_90_character_space_stays_light` 使用同一 90 角色大库存夹具验证移除未激活 UID 空间时 `inventory_decode_count=0`、仅 1 次轻量空间摘要读取且 5 秒内完成。
- 布局回归：1920×1280 宽屏下 90 卡保持 4 列同行、列间不重叠、不超出 `launcher-page-shell`，滚动可达第 90 张卡；无裁切、无重叠。

90 卡浅/深真实截图（默认输出到临时核验目录）：

```powershell
$env:GENSHIN_GO_PROFILE_SCREENSHOT_DIR = 'C:\Users\tyc\AppData\Local\Temp\opencode\ui-verify-318-regression'
nsh test .windows/tsx-profile-large.test.tsx --target windows
# 产出 profile-large-90-light.png / profile-large-90-dark.png （1920×1280）
```

截图测试在未设置 `GENSHIN_GO_PROFILE_SCREENSHOT_DIR` 时只跳过落盘，仍执行全部布局与性能断言。
