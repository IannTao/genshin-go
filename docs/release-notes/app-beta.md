体验版更新

- 验证固定标签 app-beta 的构建、包结构断言、latest.json 生成与发布后回读。
- 应用版本号统一由 nsh.json 派生，桌面入口、工作台与 Cargo.lock 保持一致。
- 同标签新增按用户安装器 Genshin-Go-Setup-<version>.exe：安装到用户目录、无需管理员、卸载默认保留用户数据；便携 zip 仍是应用内更新包。
- 更新包与安装器均未签名，只依靠 HTTPS 与 SHA-256 校验；请只从本仓库 Releases 下载。
