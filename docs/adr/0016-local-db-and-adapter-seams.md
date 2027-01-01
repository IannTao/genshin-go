# 以本机库深模块与两组外部适配接缝取代聚合启动环境

将原先分散在 `account_store`、各业务 `store.rs` 与 31 方法聚合 Trait `LauncherEnvironment` 中的本机持久化与外部副作用，收敛为 `local_db` 深模块与两组窄接缝。`local_db` 统一负责 `AppDataDir` 路径派生、建库与 `v1..=v13` 迁移、旧版 `.dpapi` 清理、短连接只读/写事务、DPAPI 凭据保护、归档原子写盘与随机标识生成；写事务统一使用 `IMMEDIATE` 并启用外键、`secure_delete` 与 `busy_timeout`，事务对象直接提供游戏角色空间存在性与当前米游社授权校验，业务模块不再持有数据库路径、自行打开连接或编写跨表原生 SQL。物理文件仍为 `launcher.sqlite3`，按 UID 归档的业务表、唯一米游社授权表、设备标识与扫描器设置继续共享同一数据库。

外部副作用按平台边界拆为两组接缝：跨平台的 `MiyoushePort` 承载扫码创建与轮询、UID 归属验证、授权检查、社区时钟与自动签到；Windows 的 `DesktopHost` 承载游戏目录发现、默认目录读写、目录校验、带插件注入的启动、官方游戏安装（可选 `GameInstaller`）、GGScanner 启动、系统目录选择与文件夹打开。业务模块只接收自身依赖的接缝与 `LocalDb` 句柄，不向页面传递聚合环境；`pub` 接口不提供凭据解密入口，也不保留测试专用故障注入开关。`settings.json` 中的默认游戏目录继续由 Windows 桌面适配器管理，不并入本机库。

生产与端到端夹具统一运行在隔离临时目录的真实 SQLite 上，夹具不再维护内存 `Profile` 假实现或按 `if let Some(scanner)` 分叉；并发授权冲突直接由真实事务的 `revision` 校验触发。「写库失败后保留原账号并可重试」的故障注入验证留在 crate 内部，通过测试用凭据适配器确定性触发。各业务域自持建表 DDL 常量并由 `local_db` 按版本注册，迁移测试按目标版本前向建库，不再依赖硬编码的 `DROP TABLE` 清单倒退版本。

该调整使本机库成为唯一持久化接缝，未来 Android 伴随端可复用跨平台米游社接缝与 `local_db` 的数据模型；本期仍保持 `rusqlite` 与 `local_db` 的 Windows 编译边界，待伴随端真正立项再放开目标平台依赖分组。

> 2026-12-05 后续修订（[#103](https://github.com/IannTao/genshin-go/issues/103)）：米游社材料同步已移除，背包与养成材料统一由内置抓包写入；`MiyoushePort` 不再包含材料同步方法。
>
> 2026-12-05 后续修订：外部 GGScanner 路线已退役，`DesktopHost` 移除 `start_scanner`，本机数据库迁移演进至 `v1..=v19` 并删除 `scanner_settings` 与 `sync_source` 表。
>
> 2026-12-14 后续修订（[#191](https://github.com/IannTao/genshin-go/issues/191)）：`settings.json` 的磁盘读写与内存快照收归 `genshin_go_core::settings::Settings` 单一写者深模块，同一把锁同时服务 UI 线程与后台官服安装任务，写入始终基于权威快照而非调用方旧副本；`DesktopHost` 移除 `load_default` 与 `save_default`，启动发现、首页选目录、安装落盘与外观/设置修改统一经由该 interface，安装仍先落盘默认目录再清理安装日志。UI 以 signal 镜像展示快照，并在写入成功或安装完成后刷新，失败写入不回写镜像；端到端夹具改用隔离临时目录中的真实 `settings.json`（以备份路径占位为目录）触发写失败，生产 interface 不保留测试专用故障开关。取舍是核心库新增互斥锁与共享快照的所有权，换取跨线程 read-modify-write 不会用陈旧内存覆盖已保存的默认游戏目录。
>
> 2026-12-15 后续修订（[#194](https://github.com/IannTao/genshin-go/issues/194)）：应用自更新、按需图片缓存与游戏插件远端目录统一复用 `genshin_go_core::http` 有界传输 module，并以类型化错误映射生成玩家文案，删除按中文子串推断失败类别的做法；生产 interface 严禁携带环境变量或全局态故障注入开关，资料包与应用更新的旧夹具环境变量及其进程级步进状态、内嵌资料包重签名生成器与假更新包写出路径均已移除，仅保留合法的 URL/本地路径覆盖与 `GENSHIN_GO_APP_UPDATE_APPLY=noop` 安全闸门。端到端故障序列改由 `scripts/check-windows.ps1` 启动的临时 `127.0.0.1` 回环 HTTP 夹具按真实 HTTP 链路驱动。
>
> 2026-12-16 后续修订（[#198](https://github.com/IannTao/genshin-go/issues/198)）：可选 `GameInstaller` 接缝由 14 个平行方法收窄为统一目录任务 interface，只保留待处理任务读取、任务执行与取消待处理任务三项能力；通用「以管理员身份重启启动器」能力统一归位 `DesktopHost::restart_elevated`，原生 Windows adapter 与隔离夹具 adapter 同步实现新的统一任务 interface。
