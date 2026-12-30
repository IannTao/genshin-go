# 官方图标解析与缓存管线（C1）

所有玩家可见的官方图标（角色、武器、圣遗物、材料、成就、图鉴、祈愿、实时便签与账户头像）都经由同一条图标管线加载。业务页面只声明一个 `IconRef`，不直接决定 URL、不持有独立缓存、也不自建桥接端点。

## 唯一 seam

- **Rust：`crates/workbench/src/icon_bridge.rs` 的 `NativeIcons.icon(request)`**
  - 接收唯一的 `IconRef` 联合请求（兼容现有各页面的旧 JSON 形状），由 `parse_icon_ref` 归一化为 `IconRef` 枚举。
  - `resolve_icon_ref` 是唯一的图标规则入口：统一调用 `item_icon` 的 `character_icon_url`、`gacha_icon_url`、`entry_icon_url`、`entry_icon_url_for_slot`、`ability_icon_url_for_kind` / `_by_kind` / `_for_name`、`resolve_item_entry` 等规则（含 #325 立绘不回落头像、#326 能力图标按身份覆盖与头像回落）。
  - 返回结构化状态：`{ status: "ready" | "missing" | "failed", path, reason }`。
  - `icon_bridge::install(encyclopedia, image_cache)` 注入与资料库、设置页、账户概览共享的**唯一 `ImageCache` 实例**；`open_library` 只打开一次缓存并由 `install_bridge_runtime` 分发给所有消费方。
- **TSX：`ui/iconLoader.ts`**
  - `IconRef` 联合类型与 `iconRefKey` 稳定键；`nativeIconFetcher` 只调用 `NativeIcons.icon`。
  - 有界 LRU（默认 2048 项）、同键 in-flight 去重、非 `ready` 结果负缓存 TTL（默认 60 秒）、`setIconFetcher` 可注入 fetcher adapter（测试/性能探针使用）。
  - `loadIcon` / `peekIcon` / `useIconPath` 供所有图标槽位复用；`ItemIcon`、`ProfileIcon`、`EntryImage`、`AchievementIcon`、`WishIcon` 与实时便签槽位只消费该模块，保留既有视觉、可访问性标签与 testID。

## 缓存优先级与网络边界

`ImageCache::load_with` 的判定顺序固定为：

1. **已有磁盘缓存命中（离线优先）**：即使 `OriginPolicy::Disabled`、Loopback 或网络不可用也直接返回缓存文件；命中会刷新 LRU 访问时间并按批刷盘。
2. 校验 URL 与受信来源（生产仅受信 HTTPS 官方 host 白名单；回环仅由隔离夹具注入）。
3. 负缓存命中（按失败类别带 TTL，过期后可恢复重试）。
4. 获取并发许可（上限 `MAX_CONCURRENT_FETCHES`），再做一次缓存/负缓存复查。
5. 同 URL in-flight 去重：leader 请求网络，follower 等待同一结果。
6. 抓取、限制大小、识别图片格式并原子写入缓存；失败按 `ImageFailure` 分类记录负缓存，返回结构化失败，不生成 SVG 占位图。

页面视觉占位始终由共享 TSX 原语（如 `RarityIcon`）根据 `src == null` 呈现；`ImageCache` 不再向调用方透传 200 余行死 SVG `Placeholder` 构造。

## 禁止事项

- 业务桥接（profile / inventory / achievements / encyclopedia / wishes / home）不得新增 `icon()` 端点，不得调用 `ImageCache::open*` 自建第二份缓存，也不得在桥接内复制 `item_icon` 解析规则。
- `encyclopedia/bridge.rs` 不再持有或打开 `ImageCache`；仅保留资料查询与投影。
- UI 页面/组件不得自建 `iconPathCache`、`Map<string, string | null>` 或永久缓存 `null` 的临时缓存；不得直接调用 `NativeProfile.icon` / `InventoryBridge.icon` / `AchievementsBridge.icon` / `EncyclopediaBridge.icon` / `NativeWishes.icon` / `NativeHomeGame.dailyNoteIcon`。
- 不得在桥接或页面代码中留有测试调用计数器；性能观测使用 `iconLoader` 的 fetcher adapter 与夹具指标。
- 不得为图标请求回退到未受信 host 或绕过 `ImageCache` 直接发网络请求。

## 验证与导航

- Rust 契约：`crates/workbench/src/icon_bridge/tests.rs`、`crates/workbench/src/image_cache/tests.rs`（离线命中、负缓存过期、并发去重、并发上限、坏图/404）。
- TSX 契约：`tests/.fixture/tsx-icon-loader.test.tsx`（fake fetcher adapter）、`tests/.fixture/tsx-icon-endpoint.test.tsx`（六类页面统一端点与共享缓存）、既有 `tsx-profile-images.test.tsx`、`tsx-home-daily-note.test.tsx` 以及其他页面夹具测试。
- 架构防复发：`icon_bridge/tests.rs` 中的 `icon_pipeline_guard` 模块测试，以及 `scripts/check-architecture.ps1` C1（由 `scripts/check-static.ps1` 零豁免调用）；失败信息指向本文件与 `NativeIcons`/`ui/iconLoader.ts`。总索引见 [docs/architecture/README.md](README.md)。
- 决策背景：`docs/adr/0014-genshin-db-encyclopedia-and-data-pack.md`、评审 C1（#337）。
- 修改任何图标/图片槽位前先读本文件，并复用 `IconRef` / `ui/iconLoader.ts` / `NativeIcons`。
