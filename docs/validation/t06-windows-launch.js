await app.setViewport(1280, 800);
console.log(JSON.stringify(app.texts()));
if (!app.texts().includes("普通启动")) {
  throw new Error("未载入新安装的默认游戏目录");
}
await app.press("普通启动");
await app.waitFor("已请求启动游戏", { timeout: 60000 });
await app.screenshot("target/t06-windows-launch.png");
console.log(JSON.stringify(app.texts()));
if (!app.texts().includes("已请求启动游戏")) {
  throw new Error("Windows 普通启动请求未成功");
}
