# 为官方游戏下载器补传输接缝并复用应用运行时

此前 `game_install::windows::install` 在 `spawn_blocking` 工作线程中同步执行文件操作，但每次进入下载分支都会新建一个 current-thread tokio runtime，再 `block_on` 异步 `download`。这让安装管理器同时拥有「阻塞线程 + 内层运行时」两层执行上下文，而 `sophon` 又直接依赖 `reqwest::Client`，安装流水线只能在整个 `GameInstaller` 适配器层被夹具替换，无法单独验证官方清单与分块下载协议。

现做两处收拢：

- **传输接缝**：`sophon` 新增 `Transfer::get(url, limit)` 单方法接缝，只负责按 URL 与上限取字节；生产适配器 `HttpTransfer` 保留原有 no-redirect、连接超时、整体超时、重试与错误分类。清单解析、构建校验、分块并发、zstd 解压与 MD5 校验仍留在 `sophon`/`windows`，因此 12 路分块并发与暂停时保存已验证前缀的边界不变。
- **运行时复用**：`windows::install` 改为接收 `&tokio::runtime::Handle`；`NativeDesktopHost::install_game` 在异步入口捕获 `Handle::current()`，连同安装任务一起送入 `spawn_blocking`。阻塞线程使用同一应用运行时 `block_on` 下载，不再创建内层 runtime；UI 仍由阻塞线程隔离，安装期间不会占用引擎线程。

`GameInstaller::install_game` 与 `InstallOperation` 接口保持不变。测试通过 `NoNetwork` 假传输证明缓存清单路径不会触网，并用 `BuildTransfer` 验证 `sophon::latest` 的清单解析；真实官方下载仍由 `ignored` 的 `official_installation` 实机探针覆盖。

> 2026-12-14 后续修订（[#195](https://github.com/IannTao/genshin-go/issues/195)）：同样的「运行时复用」原则推广到米游社账号服务。`core::account_service` 原先把每次扫码创建/轮询、UID 查询与授权检查都包进 `run()`：新建 current-thread Tokio runtime 后 `block_on` 30 秒超时包装，工作台适配器再用 `spawn_blocking` 把同步入口桥回异步端口。现在这些入口直接是 `async fn`，在应用运行时上执行，仅用 `tokio::time::timeout` 保留原有 30 秒上限；`NativeMiyousheAdapter` 的 `spawn_blocking` 桥接已删除。协议层的传输/风控收敛与测试接缝见 [ADR-0009](0009-miyoushe-communication.md) 的同日修订。
>
> 2026-12-15 后续修订（[#197](https://github.com/IannTao/genshin-go/issues/197)）：`sophon::Transfer` 传输接缝保持不变，四类游戏目录任务（安装、增量更新、校验修复、预下载）共用的任务日志原子持久化、任务锁、前置写权限探测、等待游戏退出、目录锁、备份/替换与失败回滚收敛到内部 `game_install::runtime::DirectoryTaskRuntime`。增量更新与预下载在下载前执行同一写权限探测并返回 `NeedsElevation`（UI 提供以管理员身份重启入口），四类任务通过各自日志实现同目录双向互斥；预下载直接复用 `UpdateControl`，纯透传封装与恒返回 `false` 的预下载启动阻断逻辑已删除。官服安装完成后的默认目录仍只经单写者 `Settings` 写入。
>
> 2026-12-16 后续修订（[#198](https://github.com/IannTao/genshin-go/issues/198)）：`GameInstaller` 的 14 个平行方法收窄为统一目录任务 interface（`pending(kind)`、`run(request, control)`、`discard_pending(kind)`），四类任务共享单一 `DirectoryTaskControl` 与统一阶段/进度快照；通用提权重启方法从 `GameInstaller` 移除，统一归位 `DesktopHost::restart_elevated`，原生与隔离夹具两套 adapter 同步更新。`InstallSession` 将 28 字段扁平视图状态按任务分组，5 个活跃控制与 5 段 200ms 轮询合并为单活跃任务调度、统一跨任务互斥守卫与单一进度轮询循环。增量更新与预下载在 `NeedsElevation` 时也保存待处理任务，复用校验修复一致的提示、提权重启、取消待处理任务与重启后恢复流转；仅尚未写入游戏文件的待处理任务允许被取消，预下载取消时一并清理暂存。日志与互斥行为保持 #197 既有边界不变。

