import { expect, open, test } from "nsh/test";
import { platform } from "process";

const windowsTest = platform === "windows" ? test : test.skip;

async function openNotificationCenter(app: Awaited<ReturnType<typeof open>>) {
  if (!app.shows("id:launcher-notification-center")) {
    await app.press("id:launcher-notifications-toggle");
  }
  await app.waitFor("id:launcher-notification-center");
}

async function closeNotificationCenter(app: Awaited<ReturnType<typeof open>>) {
  if (app.shows("id:launcher-notification-center")) {
    await app.wait(500);
    await app.keyboard.press("escape");
    await app.waitFor("id:launcher-notification-center", { state: "gone" });
  }
}

async function dismissLaunchToast(app: Awaited<ReturnType<typeof open>>) {
  for (let attempt = 0; attempt < 4; attempt += 1) {
    if (app.shows("id:home-launch-toast-dismiss")) {
      await app.press("id:home-launch-toast-dismiss");
      return;
    }
    await app.wait(20);
  }
}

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
  expect(app.shows("id:launcher-ordinary-launch >> text:启动游戏")).toBe(true);

  await enableFixturePlugins(app);
  await app.press("id:nav-home");
  return app;
}

async function setupCaptureWithPlugins() {
  const app = await open(".", { width: 1100, height: 1000 });
  await app.press("注模");
  await app.press("内置抓包模");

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
  expect(app.texts()).not.toContain("启动游戏");

  // 严格按子目录名字母序（AlphaTool < BetaSub < ZedPlugin）加载对应入口 .dll。
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("总游戏启动次数：1");
  await openNotificationCenter(app);
  await app.waitUntil(() => app.texts().includes("已请求启动游戏"));
  await closeNotificationCenter(app);
  await dismissLaunchToast(app);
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
  await app.waitFor("总游戏启动次数：2");
  await dismissLaunchToast(app);
  expect(app.texts()).toContain("注入顺序：AlphaTool/only.dll -> ZedPlugin/Entry.DLL");
  expect(app.texts()).toContain("常规启动次数：0");
  expect(app.texts()).toContain("总游戏启动次数：2");

  // 所有合规插件全部关闭时，恢复常规启动且不请求插件注入。
  await app.press("id:nav-plugins");
  await app.press("id:plugin-toggle-AlphaTool");
  await app.press("id:plugin-toggle-ZedPlugin");
  await app.press("id:nav-home");
  expect(app.shows("id:launcher-ordinary-launch >> text:启动游戏")).toBe(true);
  await app.press("启动游戏");
  await app.waitFor("总游戏启动次数：3");
  await openNotificationCenter(app);
  await app.waitUntil(() => app.texts().includes("已请求启动游戏"));
  expect(app.texts()).toContain("已请求启动游戏");
  await closeNotificationCenter(app);
  await dismissLaunchToast(app);
  expect(app.texts()).toContain("注入启动请求：2");
  expect(app.texts()).toContain("常规启动次数：1");
  expect(app.texts()).toContain("总游戏启动次数：3");

  // 重新开启一款插件再关闭顶层「启用注入」总开关时，直接执行常规单实例启动。
  await app.press("id:nav-plugins");
  await app.press("id:plugin-toggle-AlphaTool");
  await app.press("id:plugins-injection-switch");
  await app.press("id:nav-home");
  expect(app.shows("id:launcher-ordinary-launch >> text:启动游戏")).toBe(true);
  await app.press("启动游戏");
  await app.waitFor("总游戏启动次数：4");
  await dismissLaunchToast(app);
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
    await openNotificationCenter(app);
    await app.waitUntil(() =>
      app.texts().some(line => line.includes("插件注入启动失败：")),
    );
    expect(app.dialogs()).toHaveLength(0);
    expect(
      app.texts().some(line => line.includes("插件注入启动失败：")),
    ).toBe(true);
    expect(app.texts().some(line => line.startsWith("启动失败："))).toBe(false);
    await closeNotificationCenter(app);
    await dismissLaunchToast(app);
    expect(app.texts()).toContain(`注入启动请求：${expectedPlugins}`);
    expect(app.texts()).toContain(`常规启动次数：${expectedNormal}`);
  }

  // 等待提权期间重复点击主启动按钮，仅发起一次注入且最多只生成一个游戏实例。
  await app.press("模拟插件等待提权");
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("注入启动请求：4");
  await dismissLaunchToast(app);
  expect(app.texts()).toContain("总游戏启动次数：3");
  await app.press("放行插件提权");
  await app.waitFor("总游戏启动次数：4");
  expect(app.texts()).toContain("注入启动请求：4");
  expect(app.texts()).toContain("常规启动次数：3");

  // 提权等待期间若最终拒绝，亦不重复发起注入且静默回退只创建 1 个常规游戏实例。
  await app.press("模拟插件等待提权");
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("注入启动请求：5");
  await dismissLaunchToast(app);
  await app.press("拒绝插件提权");
  await app.waitFor("总游戏启动次数：5");
  expect(app.texts()).toContain("注入启动请求：5");
  expect(app.texts()).toContain("常规启动次数：4");
  expect(app.dialogs()).toHaveLength(0);
}, 45000);

windowsTest("coordinates built-in capture preparation before plugin injection and tracks the single game handle", async () => {
  const app = await setupCaptureWithPlugins();

  // 先准备内置抓包，此时尚未触发游戏注入或创建进程。
  await app.press("模拟内置抓包等待提权");
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("内置抓包启动请求：1");
  expect(app.texts()).toContain("注入启动请求：0");
  expect(app.texts()).toContain("总游戏启动次数：0");

  // 抓包监听就绪后执行按序注入并由抓包同步追踪该游戏进程生命周期。
  await app.press("模拟内置抓包无流量");
  await openNotificationCenter(app);
  await app.waitFor("内置抓包无流量：监听已启动，请从启动器进入游戏并完成登录。");
  await app.waitUntil(() => app.texts().includes("已请求启动游戏"));
  expect(app.texts()).toContain("已请求启动游戏");
  expect(app.texts()).toContain("注入启动请求：1");
  expect(app.texts()).toContain("常规启动次数：0");
  expect(app.texts()).toContain("总游戏启动次数：1");
  expect(app.texts()).toContain("注入顺序：AlphaTool/only.dll -> BetaSub/bin/main.dll -> ZedPlugin/Entry.DLL");
  await closeNotificationCenter(app);
  await dismissLaunchToast(app);

  // 游戏退出后关闭本次内置抓包会话。
  await app.press("模拟游戏进程退出");
  await openNotificationCenter(app);
  await app.waitUntil(() => app.texts().some(line => line.includes("游戏已退出，已结束本次同步")));
  await closeNotificationCenter(app);
  expect(app.texts()).toContain("内置抓包关闭请求：1");
}, 45000);

windowsTest("tracks fallback single game handle when plugin injection fails after capture readiness, and handles capture skip or elevation denial", async () => {
  // 场景 A：内置抓包就绪后插件注入失败静默回退，依然把该游戏进程生命周期交由同步追踪并在退出后关闭抓包会话。
  const appA = await setupCaptureWithPlugins();
  await appA.press("模拟内置抓包无流量");
  await appA.press("模拟插件取消提权");
  await appA.press("启动游戏（已启用注入）");
  await openNotificationCenter(appA);
  await appA.waitFor("内置抓包无流量：监听已启动，请从启动器进入游戏并完成登录。");
  await appA.waitUntil(() =>
    appA.texts().some(line => line.includes("插件注入启动失败：")),
  );
  expect(
    appA.texts().some(line => line.includes("插件注入启动失败：")),
  ).toBe(true);
  expect(appA.texts()).toContain("注入启动请求：1");
  expect(appA.texts()).toContain("常规启动次数：1");
  expect(appA.texts()).toContain("总游戏启动次数：1");
  expect(appA.dialogs()).toHaveLength(0);
  await closeNotificationCenter(appA);
  await dismissLaunchToast(appA);
  await appA.press("模拟游戏进程退出");
  await openNotificationCenter(appA);
  await appA.waitUntil(() => appA.texts().some(line => line.includes("游戏已退出，已结束本次同步")));
  await closeNotificationCenter(appA);
  expect(appA.texts()).toContain("内置抓包关闭请求：1");

  // 场景 B：内置抓包自身提权被取消时，报告抓包未启动原因的同时仍执行带插件注入的单实例启动。
  const appB = await setupCaptureWithPlugins();
  await appB.press("模拟内置抓包取消提权");
  await appB.press("启动游戏（已启用注入）");
  await openNotificationCenter(appB);
  await appB.waitUntil(() =>
    appB.texts().some(line => line.includes("内置抓包监听未启动：已取消内置抓包管理员权限请求")),
  );
  await appB.waitFor("总游戏启动次数：1");
  await appB.waitUntil(() => appB.texts().includes("已请求启动游戏"));
  expect(appB.texts()).toContain("已请求启动游戏");
  expect(appB.texts()).toContain("注入启动请求：1");
  expect(appB.texts()).toContain("常规启动次数：0");
  expect(appB.texts()).toContain("内置抓包启动请求：1");
  expect(appB.texts()).toContain("内置抓包关闭请求：0");
  await closeNotificationCenter(appB);
  await dismissLaunchToast(appB);

  // 场景 C：等待内置抓包期间选择「直接启动游戏」，配合注入失败静默回退单实例启动。
  await appB.press("模拟插件取消提权");
  await appB.press("模拟内置抓包等待提权");
  await appB.press("启动游戏（已启用注入）");
  await openNotificationCenter(appB);
  await appB.waitFor("正在准备内置抓包监听");
  await appB.press("直接启动游戏");
  await appB.waitFor("总游戏启动次数：2");
  await appB.waitUntil(() => appB.texts().includes("已跳过本次同步"));
  expect(appB.texts()).toContain("已跳过本次同步");
  expect(appB.texts()).toContain("注入启动请求：2");
  expect(appB.texts()).toContain("常规启动次数：1");
  expect(appB.dialogs()).toHaveLength(0);
  await closeNotificationCenter(appB);
}, 45000);

windowsTest("keeps plugin injection state independent of MiYouShe authorization and UID switching", async () => {
  const app = await setupHomeWithPlugins();

  await app.press("id:nav-account");
  await app.press("模拟扫码确认");
  await app.press("id:account-empty-scan");
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
    { timeout: 12000 },
  );
  await openNotificationCenter(app);
  await app.waitUntil(() => app.texts().some((line) => line.includes("米游社授权已保存")));
  await closeNotificationCenter(app);
  if (!app.shows("id:account-spaces-panel")) {
    await app.press("id:account-uid-switcher-toggle");
    await app.waitFor("id:account-spaces-panel");
  }
  await app.type("game-uid", "123450639");
  await app.press("id:account-create-uid");
  await app.waitUntil(() => app.shows("id:account-active-uid >> text:UID 123450639"));
  await app.press("id:account-uid-switcher-toggle");
  await app.waitFor("id:account-spaces-panel");
  await app.press("id:account-switch-uid-123456789");
  await app.waitUntil(() => app.shows("id:account-active-uid >> text:UID 123456789"));

  await app.press("首页");
  expect(app.shows("id:launcher-ordinary-launch >> text:启动游戏（已启用注入）")).toBe(true);
  await app.press("启动游戏（已启用注入）");
  await app.waitFor("总游戏启动次数：1");
  await openNotificationCenter(app);
  await app.waitUntil(() => app.texts().includes("已请求启动游戏"));
  await closeNotificationCenter(app);
  await dismissLaunchToast(app);
  expect(app.texts()).toContain("注入启动请求：1");

  await app.press("id:nav-account");
  if (!app.shows("id:account-remove-account")) {
    await app.press("id:account-manage-toggle");
    await app.waitFor("id:account-remove-account");
  }
  await app.press("id:account-remove-account");
  await app.press("account-removal-confirm");
  await app.waitFor("尚未保存米哈游账号");
  await app.press("首页");
  expect(app.shows("id:launcher-ordinary-launch >> text:启动游戏（已启用注入）")).toBe(true);
}, 45000);
