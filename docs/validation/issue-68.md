# #68 包来源接缝与提权抓包 helper 验收

本记录覆盖 Issue #68 的自动化验收范围：包来源可注入边界、pcap 快照解析、提权 helper 的启动/就绪/取消/退出错误映射，以及检查脚本的夹具注入与还原。真实 `pktmon`、Windows UAC 与游戏登录不在本票自动化范围内，按父规格 #64 的约定随 #75 在 Windows 国服官服实机记录。

## 自动化覆盖

- **包来源夹具**：`GENSHIN_GO_CAPTURE_FIXTURE` 为绝对路径时回放 `src/capture/testdata/login_handshake.json` 的以太网帧，不启动提权 helper；相对路径、缺失文件、无效 Base64 分别报错。
- **真实来源边界**：未设置夹具时经 `DesktopHost::start_capture` 启动 helper；拒绝提权返回明确的取消文案，helper 在就绪前退出、拒绝启动、就绪后异常退出均返回可处理的错误。
- **helper 生命周期**：回环测试覆盖握手令牌、就绪字节、pcap 快照回传、取消信号与退出清理；会话释放时向 helper 写入停止信号并关闭读取端。
- **pcap 解析**：覆盖小端 pcap、尾部未完整记录、非以太网链路类型与损坏头。
- **检查脚本**：`scripts/check-windows.ps1` 在根组件测试前注入夹具绝对路径，并在 `finally` 中恢复原值。

## 验证命令

```powershell
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --lib
./scripts/check-windows.ps1
```

## 验证状态

- **自动化验证（已通过，2026-11-29）**：`cargo clippy --locked --workspace --all-targets -- -D warnings` 通过；`cargo test --locked --lib` 为 `137 passed; 0 failed; 7 ignored`；`./scripts/check-windows.ps1` 完成 Rust、NSH 根组件（`165 passed, 0 failed, 7 skipped`）与隔离夹具（`60 passed, 0 failed`）全量检查。
- **Windows 实机 `pktmon`、UAC 与游戏登录**：未在本票执行，保留给父规格 #75 的实机验证记录。
