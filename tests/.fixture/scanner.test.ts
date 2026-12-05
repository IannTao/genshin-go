import { expect, open, test } from "nsh/test";
import { platform } from "process";

const windowsTest = platform === "windows" ? test : test.skip;

async function openScannerSettings(scenario = "模拟扫描服务") {
  const app = await open(".", { width: 1100, height: 1000 });
  await app.press(scenario);
  const setting = (prefix: string) => {
    const line = app.texts().find(value => value.startsWith(prefix));
    if (!line) throw new Error(prefix);
    return line.slice(prefix.length);
  };
  const program = setting("模拟程序：");
  const port = setting("模拟端口：");
  await app.press("游戏管理");
  return { app, setting, program, port };
}

async function fillScannerSettings(
  app: Awaited<ReturnType<typeof open>>,
  program: string,
  port: string,
) {
  await app.type("scanner-program", program);
  await app.clear("scanner-port");
  await app.type("scanner-port", port);
}

async function configuredScanner(scenario = "模拟扫描服务") {
  const { app, setting, program, port } = await openScannerSettings(scenario);
  await fillScannerSettings(app, program, port);
  await app.press("保存扫描设置");
  await app.waitFor("已保存扫描设置");
  await app.press("GGScanner 启动同步（兜底）");
  await app.waitFor("已切换到 GGScanner 启动同步来源");
  return { app, setting };
}

async function selectInstallation(app: Awaited<ReturnType<typeof open>>) {
  await app.press("首页");
  await app.press("选择：D:/原神");
  await app.press("确认保存目录");
}

windowsTest("keeps built-in capture as the default source and persists route changes", async () => {
  const { app, program, port } = await openScannerSettings();
  expect(app.texts()).toContain("当前来源：内置抓包");
  expect(app.texts()).toContain("GGScanner 兜底设置：未保存");

  await app.press("GGScanner 启动同步（兜底）");
  await app.waitFor("请先保存 GGScanner 扫描设置后再选择 GGScanner 启动同步来源");
  expect(app.texts()).toContain("当前来源：内置抓包");

  await fillScannerSettings(app, program, port);
  await app.press("保存扫描设置");
  await app.waitFor("已保存扫描设置");
  expect(app.texts()).toContain("GGScanner 兜底设置：已保存");
  expect(app.texts()).toContain("当前来源：内置抓包");

  await app.press("GGScanner 启动同步（兜底）");
  await app.waitFor("已切换到 GGScanner 启动同步来源");
  expect(app.texts()).toContain("当前来源：GGScanner 启动同步");

  await app.press("重新打开启动器");
  await app.press("游戏管理");
  expect(app.texts()).toContain("当前来源：GGScanner 启动同步");
  await app.press("内置抓包（默认）");
  await app.waitFor("已切换到内置抓包来源");
  expect(app.texts()).toContain("当前来源：内置抓包");

  await app.press("重新打开启动器");
  await app.press("游戏管理");
  expect(app.texts()).toContain("当前来源：内置抓包");
  await app.press("内置抓包模");
  await app.press("模拟内置抓包等待提权");
  await selectInstallation(app);
  await app.press("普通启动");
  await app.waitFor("正在准备内置抓包监听");
  expect(app.texts()).not.toContain("正在准备 GGScanner");
  await app.press("直接启动游戏");
  await app.waitFor("已跳过本次同步");
}, 60000);

windowsTest("can enter the game once while the scanner is preparing", async () => {
  const { app } = await configuredScanner("模拟扫描器未开");
  await app.press("模拟等待提权");
  await selectInstallation(app);
  await app.press("普通启动");
  await app.waitFor("正在准备 GGScanner");
  await app.press("普通启动");
  expect(app.texts()).toContain("游戏启动次数：0");
  expect(app.texts()).toContain("扫描器启动请求：1");
  await app.press("直接启动游戏");
  await app.waitFor("已请求启动游戏");
  expect(app.texts()).toContain("已跳过本次同步");
  expect(app.texts()).toContain("游戏启动次数：1");
  expect(app.texts()).toContain("扫描器关闭请求：0");
}, 30000);

for (const [action, result] of [
  ["取消本次同步", "已取消本次同步"],
  ["模拟游戏退出", "游戏已退出，已结束本次同步"],
]) {
  windowsTest(`starts the game after cold readiness and closes the dedicated scanner on ${action}`, async () => {
    const { app } = await configuredScanner("模拟扫描器未开");
    await selectInstallation(app);
    await app.press("普通启动");
    await app.waitFor("扫描器启动请求：1");
    expect(app.texts()).toContain("游戏启动次数：0");
    await app.press("模拟冷启动服务就绪");
    await app.waitFor("等待本次登录的角色数据");
    expect(app.texts()).toContain("已请求启动游戏");
    expect(app.texts()).toContain("游戏启动次数：1");
    await app.press(action);
    await app.waitFor(result);
    expect(app.texts()).toContain("游戏启动次数：1");
    expect(app.texts()).toContain("扫描器关闭请求：1");
  }, 30000);
}

for (const [scenario, failure, starts] of [
  ["模拟取消提权", "已取消 GGScanner 管理员权限请求", 1],
  ["模拟扫描程序已移除", "找不到选定的 GGScanner.exe，请重新选择抓包版程序", 0],
  ["模拟端口被占用", "GGScanner 服务错误（HTTP 404），请检查本机端口", 0],
] as const) {
  windowsTest(`reports ${scenario} and still starts the game`, async () => {
    const { app } = await configuredScanner("模拟扫描器未开");
    await app.press(scenario);
    await selectInstallation(app);
    await app.press("普通启动");
    await app.waitFor("扫描失败：" + failure);
    expect(app.texts()).toContain("已请求启动游戏");
    expect(app.texts()).toContain("游戏启动次数：1");
    expect(app.texts()).toContain(`扫描器启动请求：${starts}`);
    expect(app.texts()).toContain("扫描器关闭请求：0");
  }, 30000);
}

windowsTest("a cold scanner that never becomes ready times out and closes", async () => {
  const { app } = await configuredScanner("模拟扫描器未开");
  await selectInstallation(app);
  await app.press("普通启动");
  await app.waitFor("扫描器启动请求：1");
  await app.wait(15000);
  await app.waitFor("扫描失败：等待 GGScanner 原神管理服务就绪超时，请检查本机端口和持续同步设置");
  expect(app.texts()).toContain("已请求启动游戏");
  expect(app.texts()).toContain("游戏启动次数：1");
  expect(app.texts()).toContain("扫描器关闭请求：1");
}, 30000);

windowsTest("revalidates the game directory after scanner preparation", async () => {
  const { app } = await configuredScanner("模拟扫描器未开");
  await selectInstallation(app);
  await app.press("普通启动");
  await app.waitFor("扫描器启动请求：1");
  await app.press("模拟安装已移除");
  await app.press("模拟冷启动服务就绪");
  await app.waitFor("游戏启动失败，已结束本次同步");
  expect(app.texts().join("\n")).toContain("启动失败：目录已失效");
  expect(app.texts()).toContain("游戏启动次数：0");
  expect(app.texts()).toContain("扫描器关闭请求：1");
}, 30000);

windowsTest("cancelling sync keeps the scanner that was already running", async () => {
  const { app } = await configuredScanner();
  await selectInstallation(app);
  await app.press("普通启动");
  await app.waitFor("等待本次登录的角色数据");
  await app.press("取消本次同步");
  await app.waitFor("已取消本次同步");
  expect(app.texts()).toContain("扫描器启动请求：0");
  expect(app.texts()).toContain("扫描器关闭请求：0");
  await app.press("游戏管理");
  await app.press("检查扫描连接");
  await app.waitFor("已连接原神持续同步服务");
}, 30000);

windowsTest("routes a new login to its own persisted roster from ordinary launch", async () => {
  const { app, setting } = await configuredScanner();
  await app.press("检查扫描连接");
  await app.waitFor("已连接原神持续同步服务");
  await app.press("角色资料");
  await app.type("game-uid", "123450042");
  await app.press("创建 UID 数据空间");
  await app.press("重新打开启动器");
  await app.press("选择：D:/原神");
  await app.press("确认保存目录");
  await app.press("普通启动");
  await app.waitFor("已请求启动游戏");
  await app.waitFor("等待本次登录的角色数据");
  await app.press("普通启动");
  expect(app.texts()).toContain("游戏启动次数：1");
  await app.press("模拟旧会话更新");
  await app.wait(2300);
  expect(app.texts()).toContain("等待本次登录的角色数据");
  await app.press("模拟角色尚未到达");
  await app.waitFor("等待本次登录的完整角色列表");
  await app.press("模拟过期角色修订");
  await app.wait(2300);
  expect(app.texts()).toContain("等待本次登录的完整角色列表");
  await app.press("准备新登录快照");
  await app.wait(150);
  const published = Date.now();
  await app.press("发布新登录快照");
  await app.waitFor("已同步 UID 987650042 的 2 条已拥有角色记录");
  const completed = Date.now();
  await app.press("重新打开启动器");
  await app.press("角色资料");
  expect(app.texts()).toContain("当前游戏 UID：123450042");
  expect(app.texts()).toContain("已拥有角色尚未同步");
  await app.press("切换至 UID：987650042");
  expect(app.texts()).toContain("空（风元素） · 等级 80 · 突破 5 · 命座 4 · 天赋 6/7/8");
  expect(app.texts()).toContain("空（岩元素） · 等级 80 · 突破 5 · 命座 2 · 天赋 5/6/7");
  expect(app.texts()).toContain("来源路线：GGScanner 启动同步");
  await app.press("id:roster-character-Traveler-Anemo");
  expect(app.shows("id:encyclopedia-detail-characters-aether")).toBe(true);
  expect(app.texts().join("\n")).toContain("角色资料 → 角色 空");
  await app.press("id:encyclopedia-detail-back");
  expect(app.shows("id:launcher-page-title >> text:角色资料")).toBe(true);
  expect(app.texts()).toContain("空（风元素） · 等级 80 · 突破 5 · 命座 4 · 天赋 6/7/8");
  const source = new Date(Number(setting("模拟来源毫秒："))).toISOString().replace("T", " ").replace("Z", " UTC");
  expect(app.texts()).toContain("来源时间：" + source);
  const received = setting("本机接收时间：");
  const receivedMs = Date.parse(received.replace(" ", "T").replace(" UTC", "Z"));
  expect(receivedMs).toBeGreaterThan(Number(setting("模拟来源毫秒：")));
  expect(receivedMs).toBeGreaterThanOrEqual(published);
  expect(receivedMs).toBeLessThanOrEqual(completed);
  expect(app.texts()).not.toContain("切换至 UID：111110042");
  await app.press("模拟等待登录");
  await app.press("首页");
  await app.press("普通启动");
  await app.waitFor("等待本次登录的角色数据");
  await app.press("模拟无效角色列表");
  await app.waitFor("扫描失败：GGScanner 的角色列表无效");
  await app.press("角色资料");
  expect(app.texts()).toContain("角色记录：2 条");
  expect(app.texts()).toContain("本机接收时间：" + received);
}, 60000);

windowsTest("launches normally when continuous sync is disabled or capture fails", async () => {
  const { app } = await configuredScanner();
  await app.press("模拟等待登录");
  await app.press("检查扫描连接");
  await app.waitFor("已连接持续同步服务，等待游戏登录");
  await selectInstallation(app);
  for (const [scenario, failure] of [
    ["模拟服务禁用", "持续同步已禁用，请在 GGScanner 勾选持续同步并重启原神管理服务"],
    ["模拟采集失败", "GGScanner 采集失败，请查看扫描器诊断并重启管理服务"],
    ["模拟来源缺失", "GGScanner 快照格式无效"],
    ["模拟 UID 无效", "GGScanner 快照缺少可信游戏 UID"],
  ]) {
    await app.press(scenario);
    await app.press("普通启动");
    await app.waitFor("扫描失败：" + failure);
    expect(app.texts()).toContain("已请求启动游戏");
  }
  await app.press("模拟安装已移除");
  await app.press("普通启动");
  expect(app.texts().join("\n")).toContain("启动失败：目录已失效");
  expect(app.texts()).toContain("游戏启动次数：4");
}, 60000);

windowsTest("syncs growth materials from MiYouShe for the authorized UID while preserving equipment", async () => {
  const { app } = await configuredScanner();
  await app.press("角色资料");
  await app.type("game-uid", "123456789");
  await app.press("创建 UID 数据空间");
  await app.press("背包仓库");
  expect(app.texts()).not.toContain("从米游社同步材料");
  expect(app.texts()).toContain("使用当前已授权米哈游账号绑定的 UID 时，可直接从米游社同步材料。");

  await app.type("inventory-file", "../../tests/data/genshinData_GOOD_2026_10_09_08_00.json");
  await app.press("读取 GOOD 文件");
  await app.type("inventory-captured-at", "+08:00");
  await app.press("预览背包导入至 UID 123456789");
  await app.press("备份并确认完整导入");

  await app.press("米游社");
  await app.press("扫码添加米哈游账号");
  await app.press("模拟扫码确认");
  await app.waitFor("米游社授权已保存");

  await app.press("背包仓库");
  await app.press("从米游社同步材料");
  await app.waitUntil(() => app.texts().some(line => line.startsWith("已从米游社同步 UID 123456789 的 2 种材料。同步前备份：")));
  await app.press("材料");
  expect(app.texts()).toContain("来源：MiYouShe-Calculator · GOOD v3");
  expect(app.texts()).toContain("SmallLampGrass · 数量 2");
  expect(app.texts()).toContain("Mora · 数量 250000");
  await app.press("武器");
  expect(app.texts().join("\n")).toContain("DullBlade · 等级 20");

  await app.press("角色资料");
  await app.press("养成计划");
  await app.press("角色养成计划");
  await app.type("growth-search", "安柏");
  await app.press("规划安柏");
  await app.clear("growth-current-level");
  await app.type("growth-current-level", "20");
  await app.clear("growth-target-level");
  await app.type("growth-target-level", "20");
  await app.clear("growth-target-phase");
  await app.type("growth-target-phase", "1");
  expect(app.texts()).toContain("摩拉 · 需求 20000 · 抓包库存 250000 · 缺口 0");
  expect(app.texts()).toContain("小灯草 · 需求 3 · 抓包库存 2 · 缺口 1");

  await app.press("背包仓库");
  await app.press("模拟米游社材料同步失败");
  await app.press("从米游社同步材料");
  await app.waitFor("米游社材料同步失败：米游社授权已失效，请重新扫码");
  await app.press("材料");
  expect(app.texts()).toContain("SmallLampGrass · 数量 2");

  await app.press("模拟米游社材料更新");
  await app.press("从米游社同步材料");
  await app.waitUntil(() => app.texts().some(line => line.startsWith("已从米游社同步 UID 123456789 的 2 种材料。同步前备份：")));
  await app.press("材料");
  expect(app.texts()).toContain("SmallLampGrass · 数量 15");

  await app.press("角色资料");
  await app.type("game-uid", "987654321");
  await app.press("创建 UID 数据空间");
  await app.press("背包仓库");
  expect(app.texts()).not.toContain("从米游社同步材料");

  await app.press("重新打开启动器");
  await app.press("角色资料");
  await app.press("切换至 UID：123456789");
  await app.press("背包仓库");
  await app.press("材料");
  expect(app.texts()).toContain("SmallLampGrass · 数量 15");
  await app.press("武器");
  expect(app.texts().join("\n")).toContain("DullBlade · 等级 20");
}, 90000);

windowsTest("saves and disables scanner sync in Game Management and routes login B without changing browsed UID A or tab", async () => {
  const { app, setting, program, port } = await openScannerSettings();
  expect(app.texts()).toContain("GGScanner 兜底设置：未保存");
  await fillScannerSettings(app, program, port);
  await app.press("检查扫描连接");
  await app.waitFor("已连接原神持续同步服务");
  await app.press("保存扫描设置");
  await app.waitFor("已保存扫描设置");
  expect(app.texts()).toContain("GGScanner 兜底设置：已保存");
  await app.press("GGScanner 启动同步（兜底）");
  await app.waitFor("已切换到 GGScanner 启动同步来源");

  await app.press("角色资料");
  await app.type("game-uid", "123450531");
  await app.press("创建 UID 数据空间");
  expect(app.texts()).toContain("UID 123450531 的已拥有角色");
  expect(app.texts()).toContain("已拥有角色尚未同步");
  expect(app.texts().some(t => t.startsWith("UID 123450531 暂无已拥有角色记录。下一步："))).toBe(true);

  await app.press("养成计划");
  await selectInstallation(app);
  await app.press("普通启动");
  await app.waitFor("已请求启动游戏");
  await app.waitFor("等待本次登录的角色数据");

  await app.press("准备新登录快照");
  await app.wait(150);
  const published = Date.now();
  await app.press("发布新登录快照");
  await app.waitFor("已同步 UID 987650042 的 2 条已拥有角色记录");
  const completed = Date.now();

  await app.press("角色资料");
  expect(app.texts()).toContain("当前游戏 UID：123450531");
  expect(app.spanStyle("id:profile-tab-growth >> text:养成计划").fontWeight).toBe(700);
  expect(app.texts()).toContain("UID 123450531 的角色养成计划");
  expect(app.texts()).toContain("切换至 UID：987650042");

  await app.press("已拥有角色");
  expect(app.texts()).toContain("UID 123450531 的已拥有角色");
  expect(app.texts().some(t => t.startsWith("UID 123450531 暂无已拥有角色记录。下一步："))).toBe(true);
  expect(app.texts()).not.toContain("角色记录：2 条");

  await app.press("切换至 UID：987650042");
  expect(app.spanStyle("id:profile-tab-roster >> text:已拥有角色").fontWeight).toBe(700);
  expect(app.texts()).toContain("UID 987650042 的已拥有角色");
  expect(app.texts()).toContain("角色记录：2 条");
  expect(app.texts()).toContain("空（风元素） · 等级 80 · 突破 5 · 命座 4 · 天赋 6/7/8");
  expect(app.texts()).toContain("空（岩元素） · 等级 80 · 突破 5 · 命座 2 · 天赋 5/6/7");
  const source = new Date(Number(setting("模拟来源毫秒："))).toISOString().replace("T", " ").replace("Z", " UTC");
  expect(app.texts()).toContain("来源时间：" + source);
  const received = setting("本机接收时间：");
  const receivedMs = Date.parse(received.replace(" ", "T").replace(" UTC", "Z"));
  expect(receivedMs).toBeGreaterThan(Number(setting("模拟来源毫秒：")));
  expect(receivedMs).toBeGreaterThanOrEqual(published);
  expect(receivedMs).toBeLessThanOrEqual(completed);

  await app.press("切换至 UID：123450531");
  expect(app.spanStyle("id:profile-tab-roster >> text:已拥有角色").fontWeight).toBe(700);
  expect(app.texts()).toContain("UID 123450531 的已拥有角色");
  expect(app.texts().some(t => t.startsWith("UID 123450531 暂无已拥有角色记录。下一步："))).toBe(true);

  await app.press("前往游戏管理");
  expect(app.shows("id:launcher-page-title >> text:游戏管理")).toBe(true);
  await app.press("停用 GGScanner 兜底来源");
  await app.waitFor("已停用 GGScanner 兜底来源");
  expect(app.texts()).toContain("GGScanner 兜底设置：未保存");
  expect(app.texts()).toContain("当前来源：内置抓包");

  await app.press("重新打开启动器");
  await app.press("游戏管理");
  expect(app.texts()).toContain("GGScanner 兜底设置：未保存");
  expect(app.texts()).toContain("当前来源：内置抓包");
  await app.press("首页");
  await app.press("普通启动");
  await app.waitFor("已请求启动游戏");
  expect(app.texts()).toContain("游戏启动次数：2");
  expect(app.texts()).toContain("扫描器启动请求：0");
  expect(app.texts()).not.toContain("等待本次登录的角色数据");

  await app.press("角色资料");
  expect(app.texts()).toContain("当前游戏 UID：123450531");
}, 60000);
