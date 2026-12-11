稳定版更新

- 统一应用版本号：nsh.json 的 version/build 成为唯一事实源，构建产物与清单版本一致。
- 建立应用更新发布流水线，稳定通道使用固定标签 app，体验通道使用 app-beta。
- 更新包未签名，只依靠 HTTPS 与 SHA-256 校验；请只从本仓库 Releases 下载。
