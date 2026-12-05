# 以单一启动编排模块取代首页托管扫描器

首页原先在点击启动时先构造 `start_game` 闭包，再交给 `scanner::Sync::launch` 托管；未配置扫描器也要经过扫描器的类型与状态机，形成首页对扫描器的控制流倒置。防重入因此散落在首页 `launching`、扫描器 `is_active` 与进程级 `INJECTION_LAUNCH_ACTIVE` 三处，目录校验散落在首页、启动闭包与平台适配器三层，插件按钮读内存状态而启动时重新读盘，启动结果与扫描进度又分属两条互不知情的消息通道。

现新增 `src/launcher/launch.rs` 的 `GameLauncher` 作为唯一启动编排深模块，对外只暴露 `request()`、`label()` 与 `status()`。`request()` 独占单重防重入守卫，覆盖「目录校验 → 可选扫描器准备 → 插件计划 → 注入或静默回退普通启动 → 扫描器追踪」全过程；重复点击、提权等待与同步等待期间均不再产生第二次启动。首页只保留目录选择与管理 UI，不再构造启动闭包，也不再判断扫描器阶段。

扫描器接缝改为 `prepare() -> Option<PreparedScan>` 与 `track(prepared, started, game)`：编排器拥有「准备 → 启动 → 追踪」顺序，扫描器只负责自身准备超时、跳过/取消、登录快照与专用实例生命周期。`Sync::launch(闭包)`、`LaunchStart`、`is_active()` 与进程级 `InjectionLaunchGuard` 一并删除；`Launched` 守卫由编排器持有到扫描追踪结束。

插件侧新增窄接缝 `PluginInjection`（`is_ready()` + `injectable_dlls()`），按钮标签与实际注入列表使用同一份内存状态，不再在启动时重读 `plugins-state.json`。目录校验保留两阶段：点击时先校验以避免为失效目录启动扫描器，扫描器准备完成后再次校验同一路径以覆盖「准备期间目录被移除」；两处共用同一 helper，现有文案与 `InstallationState.message` / `Sync.message` 两条消息通道保持不变。

> 2026-12-05 后续修订：外部 GGScanner 已退役并整体移除，`GameLauncher` 不再持有可选 `scanner::Sync`，普通启动仅编排内置抓包与插件注入。
