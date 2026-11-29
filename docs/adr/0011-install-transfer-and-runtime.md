# 为官方游戏下载器补传输接缝并复用应用运行时

此前 `game_install::windows::install` 在 `spawn_blocking` 工作线程中同步执行文件操作，但每次进入下载分支都会新建一个 current-thread tokio runtime，再 `block_on` 异步 `download`。这让安装管理器同时拥有「阻塞线程 + 内层运行时」两层执行上下文，而 `sophon` 又直接依赖 `reqwest::Client`，安装流水线只能在整个 `GameInstaller` 适配器层被夹具替换，无法单独验证官方清单与分块下载协议。

现做两处收拢：

- **传输接缝**：`sophon` 新增 `Transfer::get(url, limit)` 单方法接缝，只负责按 URL 与上限取字节；生产适配器 `HttpTransfer` 保留原有 no-redirect、连接超时、整体超时、重试与错误分类。清单解析、构建校验、分块并发、zstd 解压与 MD5 校验仍留在 `sophon`/`windows`，因此 12 路分块并发与暂停时保存已验证前缀的边界不变。
- **运行时复用**：`windows::install` 改为接收 `&tokio::runtime::Handle`；`NativeDesktopHost::install_game` 在异步入口捕获 `Handle::current()`，连同安装任务一起送入 `spawn_blocking`。阻塞线程使用同一应用运行时 `block_on` 下载，不再创建内层 runtime；UI 仍由阻塞线程隔离，安装期间不会占用引擎线程。

`GameInstaller::install_game` 与 `InstallOperation` 接口保持不变。测试通过 `NoNetwork` 假传输证明缓存清单路径不会触网，并用 `BuildTransfer` 验证 `sophon::latest` 的清单解析；真实官方下载仍由 `ignored` 的 `official_installation` 实机探针覆盖。
