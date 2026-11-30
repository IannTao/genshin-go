import { expect, open, test } from "nsh/test";
import { platform } from "process";

const windowsTest = platform === "windows" ? test : test.skip;

async function enableFixturePlugins(app: Awaited<ReturnType<typeof open>>) {
  await app.press("id:nav-plugins");
  await app.press("id:plugins-injection-switch");
  await app.press("id:plugins-confirm-accept");
  await app.setLifecycle("background");
  await app.press("放插件");
  await app.press("加Beta插件");
  await app.setLifecycle("active");
}

async function setupHomeWithPlugins() {
  const app = await open(".", { width: 1100, height: 1000 });
  await app.press("注模");
  await app.press("选择：D:/原神");
  await app.press("确认保存目录");
  expect(app.shows("id:launcher-ordinary-launch >> text:普通启动")).toBe(true);

  await enableFixturePlugins(app);
  await app.press("id:nav-home");
  return app;
}

async function setupScannerWithPlugins() {
  const app = await open(".", { width: 1100, height: 1000 });
  await app.press("注模");
  await app.press("模拟扫描器未开");
  const setting = (prefix: string) => {
    const line = app.texts().find(value => value.startsWith(prefix));
    if (!line) throw new Error(prefix);
    return line.slice(prefix.length);
  };
  const program = setting("模拟程序：");
  const port = setting("模拟端口：");
  await app.press("游戏管理");
  await app.type("scanner-program", program);
  await app.clear("scanner-port");
  await app.type("scanner-port", port);
  await app.press("保存扫描设置");
  await app.waitFor("已保存扫描设置");
  await app.press("GGScanner 启动同步（兜底）");
  await app.waitFor("已切换到 GGScanner 启动同步来源");

  await enableFixturePlugins(app);

  await app.press("首页");
  await app.press("选择：D:/原神");
  await app.press("确认保存目录");
  expect(app.shows("id:launcher-ordinary-launch >> text:启动游戏（已启用注入）")).toBe(true);
  return app;
}

windowsTest("updates home launch button state and injects enabled plugins in directory alphabetical order", async () => {
  const app = await setupHomeWithPlugins();

  // 开启注入且存在已启用合规插件时，单一主启动按钮展示已启用注入状态。
  expect(app.count("id:launcher-ordinary-launch")).toBe(1);
  expect(app.shows("id:launcher-ordinary-launch >> text:启动游戏（已启用注入）")).toBe(true);
  expect(app.texts()).not.toContain("普通启动");

  // 严格按子目录名字母序（AlphaTool < BetaSub < ZedPlugin）加载对应入口 .dll。
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("已请求启动游戏");
  expect(app.texts()).toContain("注入启动请求：1");
  expect(app.texts()).toContain("常规启动次数：0");
  expect(app.texts()).toContain("总游戏启动次数：1");
  expect(app.texts()).toContain("注入顺序：AlphaTool/only.dll -> BetaSub/bin/main.dll -> ZedPlugin/Entry.DLL");

  // 关闭其中一款插件 BetaSub 后，仅注入剩余已启用插件，仍按字母序。
  await app.press("id:nav-plugins");
  await app.press("id:plugin-toggle-BetaSub");
  await app.press("id:nav-home");
  expect(app.shows("id:launcher-ordinary-launch >> text:启动游戏（已启用注入）")).toBe(true);
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("注入启动请求：2");
  expect(app.texts()).toContain("注入顺序：AlphaTool/only.dll -> ZedPlugin/Entry.DLL");
  expect(app.texts()).toContain("常规启动次数：0");
  expect(app.texts()).toContain("总游戏启动次数：2");

  // 所有合规插件全部关闭时，恢复常规「普通启动」且不请求插件注入。
  await app.press("id:nav-plugins");
  await app.press("id:plugin-toggle-AlphaTool");
  await app.press("id:plugin-toggle-ZedPlugin");
  await app.press("id:nav-home");
  expect(app.shows("id:launcher-ordinary-launch >> text:普通启动")).toBe(true);
  await app.press("普通启动");
  expect(app.texts()).toContain("已请求启动游戏");
  expect(app.texts()).toContain("注入启动请求：2");
  expect(app.texts()).toContain("常规启动次数：1");
  expect(app.texts()).toContain("总游戏启动次数：3");

  // 重新开启一款插件再关闭顶层「启用注入」总开关时，直接执行常规单实例启动。
  await app.press("id:nav-plugins");
  await app.press("id:plugin-toggle-AlphaTool");
  await app.press("id:plugins-injection-switch");
  await app.press("id:nav-home");
  expect(app.shows("id:launcher-ordinary-launch >> text:普通启动")).toBe(true);
  await app.press("普通启动");
  expect(app.texts()).toContain("注入启动请求：2");
  expect(app.texts()).toContain("常规启动次数：2");
  expect(app.texts()).toContain("总游戏启动次数：4");
}, 45000);

windowsTest("silently falls back to single-instance normal launch without blocking dialog on injection failures or double-clicks", async () => {
  const app = await setupHomeWithPlugins();

  let expectedPlugins = 0;
  let expectedNormal = 0;
  let expectedTotal = 0;
  for (const scenario of [
    "模拟插件取消提权",
    "模拟插件挂起创建失败",
    "模拟插件注入异常",
  ]) {
    await app.press(scenario);
    await app.press("启动游戏（已启用注入）");
    expectedPlugins += 1;
    expectedNormal += 1;
    expectedTotal += 1;
    await app.waitFor(`总游戏启动次数：${expectedTotal}`);
    expect(app.dialogs()).toHaveLength(0);
    expect(app.texts()).toContain("已请求启动游戏");
    expect(app.texts()).toContain(`注入启动请求：${expectedPlugins}`);
    expect(app.texts()).toContain(`常规启动次数：${expectedNormal}`);
    expect(app.texts().some(line => line.startsWith("启动失败："))).toBe(false);
  }

  // 等待提权期间重复点击主启动按钮，仅发起一次注入且最多只生成一个游戏实例。
  await app.press("模拟插件等待提权");
  await app.press("启动游戏（已启用注入）");
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("注入启动请求：4");
  expect(app.texts()).toContain("总游戏启动次数：3");
  await app.press("放行插件提权");
  await app.waitFor("总游戏启动次数：4");
  expect(app.texts()).toContain("注入启动请求：4");
  expect(app.texts()).toContain("常规启动次数：3");

  // 提权等待期间若最终拒绝，亦不重复发起注入且静默回退只创建 1 个常规游戏实例。
  await app.press("模拟插件等待提权");
  await app.press("启动游戏（已启用注入）");
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("注入启动请求：5");
  await app.press("拒绝插件提权");
  await app.waitFor("总游戏启动次数：5");
  expect(app.texts()).toContain("注入启动请求：5");
  expect(app.texts()).toContain("常规启动次数：4");
  expect(app.dialogs()).toHaveLength(0);
}, 45000);

windowsTest("coordinates GGScanner preparation before plugin injection and tracks the single game handle", async () => {
  const app = await setupScannerWithPlugins();

  // 先准备 GGScanner，此时尚未触发游戏注入或创建进程。
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("扫描器启动请求：1");
  expect(app.texts()).toContain("注入启动请求：0");
  expect(app.texts()).toContain("总游戏启动次数：0");

  // 扫描器就绪后执行按序注入并由扫描器追踪该游戏进程生命周期。
  await app.press("模拟冷启动服务就绪");
  await app.waitFor("等待本次登录的角色数据");
  expect(app.texts()).toContain("已请求启动游戏");
  expect(app.texts()).toContain("注入启动请求：1");
  expect(app.texts()).toContain("常规启动次数：0");
  expect(app.texts()).toContain("总游戏启动次数：1");
  expect(app.texts()).toContain("注入顺序：AlphaTool/only.dll -> BetaSub/bin/main.dll -> ZedPlugin/Entry.DLL");

  // 游戏退出后通知本次专用扫描器正常关闭。
  await app.press("模拟游戏退出");
  await app.waitFor("游戏已退出，已结束本次同步");
  expect(app.texts()).toContain("扫描器关闭请求：1");
}, 45000);

windowsTest("tracks fallback single game handle when plugin injection fails after scanner readiness, and handles scanner skip or elevation denial", async () => {
  // 场景 A：冷启动扫描器就绪后插件注入失败静默回退，依然把该游戏进程生命周期交由扫描器追踪并在退出后关闭扫描器。
  const appA = await setupScannerWithPlugins();
  await appA.press("模拟插件取消提权");
  await appA.press("启动游戏（已启用注入）");
  await appA.waitFor("扫描器启动请求：1");
  await appA.press("模拟冷启动服务就绪");
  await appA.waitFor("等待本次登录的角色数据");
  expect(appA.texts()).toContain("已请求启动游戏");
  expect(appA.texts()).toContain("注入启动请求：1");
  expect(appA.texts()).toContain("常规启动次数：1");
  expect(appA.texts()).toContain("总游戏启动次数：1");
  expect(appA.dialogs()).toHaveLength(0);
  await appA.press("模拟游戏退出");
  await appA.waitFor("游戏已退出，已结束本次同步");
  expect(appA.texts()).toContain("扫描器关闭请求：1");

  // 场景 B：冷启动扫描器自身提权被取消时，报告扫描失败原因的同时仍执行带插件注入的单实例启动。
  const appB = await setupScannerWithPlugins();
  await appB.press("模拟取消提权");
  await appB.press("启动游戏（已启用注入）");
  await appB.waitFor("扫描失败：已取消 GGScanner 管理员权限请求");
  await appB.waitFor("总游戏启动次数：1");
  expect(appB.texts()).toContain("已请求启动游戏");
  expect(appB.texts()).toContain("注入启动请求：1");
  expect(appB.texts()).toContain("常规启动次数：0");
  expect(appB.texts()).toContain("扫描器启动请求：1");
  expect(appB.texts()).toContain("扫描器关闭请求：0");

  // 场景 C：等待扫描器期间选择「直接启动游戏」，配合注入失败静默回退单实例启动。
  await appB.press("模拟插件取消提权");
  await appB.press("模拟等待提权");
  await appB.press("启动游戏（已启用注入）");
  await appB.waitFor("正在准备 GGScanner");
  await appB.press("直接启动游戏");
  await appB.waitFor("总游戏启动次数：2");
  expect(appB.texts()).toContain("已跳过本次同步");
  expect(appB.texts()).toContain("注入启动请求：2");
  expect(appB.texts()).toContain("常规启动次数：1");
  expect(appB.dialogs()).toHaveLength(0);
}, 45000);

windowsTest("keeps plugin injection state independent of MiYouShe authorization and UID switching", async () => {
  const app = await setupHomeWithPlugins();

  await app.press("米游社");
  await app.press("扫码添加米哈游账号");
  await app.press("模拟扫码确认");
  await app.waitFor("米游社授权已保存");
  await app.press("角色资料");
  await app.type("game-uid", "123450639");
  await app.press("创建 UID 数据空间");
  await app.press("切换至 UID：123456789");

  await app.press("首页");
  expect(app.shows("id:launcher-ordinary-launch >> text:启动游戏（已启用注入）")).toBe(true);
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("总游戏启动次数：1");
  expect(app.texts()).toContain("注入启动请求：1");

  await app.press("米游社");
  await app.press("管理授权");
  app.onDialog(() => "确认移除账号：10001");
  await app.press("移除账号：10001");
  await app.waitFor("尚未保存米哈游账号");
  await app.press("首页");
  expect(app.shows("id:launcher-ordinary-launch >> text:启动游戏（已启用注入）")).toBe(true);
}, 45000);
