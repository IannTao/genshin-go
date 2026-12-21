# 统一提权握手并移除插件注入的 C# 回退实现

此前插件注入的提权握手在 `native_environment/process.rs` 中重复展开：插件注入与 GGScanner 各自创建 localhost TCP 监听、生成令牌、在独立线程发起 `runas`、等待助手连接或提前退出，并各自维护超时与错误文案。插件注入还保留两条实现路径：原生入口通过 `--internal-inject-launch` 复用 Rust 注入代码，非原生入口（如 `nsh run`）则运行 `inject-process.ps1`，其中内嵌一份完整的 C# 注入实现。两份实现必须同步维护进程创建、远程线程加载、句柄复制与恢复语义。

现新增 `src/native_environment/elevation.rs`：

- `Handshake::bind()` 统一创建仅回环监听的 TCP 端点与一次性令牌；
- `Handshake::accept()` 统一在独立线程发起提权、等待助手进程、接受连接，并识别助手在连接前退出；
- `AcceptError` 区分通道、线程启动、提权取消、超时与提前退出，由插件注入与 GGScanner 分别翻译为既有文案；
- 插件注入保留 15 秒连接超时；GGScanner 保持原有的无连接超时行为，但新增助手提前退出识别，避免助手失败时永久等待。

插件注入不再保留 C# 回退。`prepare_desktop_host()` 同时接入原生 `main.rs` 与 `#[native_module]` 注册入口，使 `cargo run`、`nsh run` 及 NSH 打包运行器都在挂载 UI 前识别隐藏的助手参数并执行 Rust 注入；只有既不经过原生入口、也不触发注册入口的宿主才返回「当前运行方式不支持管理员插件注入」，由启动编排器按既有约定静默回退普通启动。`inject-process.ps1` 删除，Rust 注入流水线成为唯一实现。GGScanner 助手仍使用 `scanner-process.ps1`，但只通过共享握手模块连接。

协议保持不变：localhost TCP、首行握手令牌；插件注入随后传 JSON 请求并读 JSON 响应，GGScanner 随后读单字节确认并保持连接以请求正常关闭。用户可见的取消、超时、握手失败与静默回退文案保持不变。真实 UAC 与进程注入仍由 `docs/validation/` 的实机记录覆盖；自动化测试聚焦握手错误映射、令牌与监听构造，以及现有 NSH 夹具的取消提权与静默回退场景。

> 2026-12-05 后续修订：外部 GGScanner 提权助手已随其退役一并删除，`Handshake::accept` 收紧为统一必选超时，仅服务插件注入与内置抓包。

> 2026-12-21 后续修订（[#255](https://github.com/IannTao/genshin-go/issues/255)）：`prepare_desktop_host()` 仍负责解析 `#[native_module]` 注册入口传入的隐藏助手参数，但“允许自我提权”的 `SUPPORTS_SELF_ELEVATION` 标记改由真实桌面入口在挂载 UI 前启用：NSH 生成的 Windows 宿主/打包运行器通过 `#[native_components(windows)]` 的 `prepare_desktop_startup()` 启用；[#254](https://github.com/IannTao/genshin-go/issues/254) 进一步删除了独立 Rust `apps/desktop/src/main.rs`，访问入口统一收敛到 `apps/desktop/src/lib.rs` 的 NSH 原生模块注册。`nsh test` 无头运行器只调用 `#[native_module]` 注册入口、不触发 `native_components`，因此 `restart_elevated`、插件注入与内置抓包提权在测试进程中一律返回不支持，不会调用 `ShellExecute runas` 触发 UAC；根组件 `App` 在未设置 `GENSHIN_GO_DATA_DIR` 的调试构建中也会拒绝挂载，防止裸跑 `nsh test` 触碰真实数据目录。
