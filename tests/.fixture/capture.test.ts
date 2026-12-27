import { expect, open, test } from "nsh/test";
import { platform } from "process";
import {
  closeNotificationCenter,
  confirmDirectory,
  dismissLaunchToast,
  openNotificationCenter,
  pressWhenReady,
  waitForGone,
  waitForText,
} from "./ui-test-helpers";

const windowsTest = platform === "windows" ? test : test.skip;
const CAPTURE_WINDOW = { width: 1600, height: 1000 } as const;

type TestApp = Awaited<ReturnType<typeof open>>;

function openCaptureApp() {
  return open(".", CAPTURE_WINDOW);
}

async function launchFrom(app: TestApp, scenario: string) {
  await pressWhenReady(app, scenario);
  await confirmDirectory(app);
  await pressWhenReady(app, "id:launcher-ordinary-launch");
  await dismissLaunchToast(app);
}

async function reopenLauncher(app: TestApp) {
  await pressWhenReady(app, "重新打开启动器");
  await app.waitFor("id:launcher-home", { timeout: 12000 });
}

async function expectLaunchOnlyFallback(app: TestApp) {
  await openNotificationCenter(app);
  await waitForText(app, "已改为直接启动游戏");
  await waitForText(app, "已请求启动游戏");
  await waitForText(app, "请求启动：D:/原神");
  await waitForText(app, "内置抓包启动请求：1");
  await waitForText(app, "内置抓包关闭请求：0");
  expect(app.texts().some(line => line.includes("已改为直接启动游戏"))).toBe(true);
  expect(app.texts()).toContain("已请求启动游戏");
  expect(app.texts()).toContain("请求启动：D:/原神");
  expect(app.texts()).toContain("内置抓包启动请求：1");
  expect(app.texts()).toContain("内置抓包关闭请求：0");
  await closeNotificationCenter(app);
}

windowsTest(
  "replays a complete login, saves the four categories, and stops by itself",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包完整登录");
    await openNotificationCenter(app);
    await app.waitUntil(
      () =>
        app
          .texts()
          .some(line => line.includes("已同步 UID 800000001：角色 3，武器 5，圣遗物 5，成就 3；更新时间")),
      { timeout: 20000 },
    );
    await app.waitUntil(() => app.texts().some(line => line.includes("四类已收齐，本次同步已结束")), {
      timeout: 20000,
    });
    await waitForText(app, "内置抓包关闭请求：1", 12000);
    expect(app.texts()).toContain("请求启动：D:/原神");
    expect(app.texts()).toContain("内置抓包启动请求：1");
    expect(app.texts()).toContain("内置抓包关闭请求：1");
    await closeNotificationCenter(app);

    await reopenLauncher(app);
    await pressWhenReady(app, "id:nav-profile");
    await app.waitFor("id:launcher-page-title >> text:已拥有角色", { timeout: 12000 });
    await app.waitFor("id:profile-header-sync >> text:上次采集", { timeout: 12000 });
    await app.waitFor("id:roster-character-open-Jean-none", { timeout: 12000 });
    expect(app.texts()).toContain("UID 800000001");
    expect(app.texts()).not.toContain("条目");
    expect(app.texts()).toContain("上次采集");
    expect(app.shows("id:profile-header-sync")).toBe(true);
    expect(app.shows("id:roster-character-open-Jean-none")).toBe(true);
    expect(app.shows("id:profile-character-detail-avatar-strip")).toBe(false);
    await app.press("id:roster-character-open-Jean-none");
    await app.waitFor("id:profile-character-detail", { timeout: 12000 });
    await app.waitFor("id:profile-character-detail-name >> text:琴", { timeout: 12000 });
    expect(app.shows("id:profile-character-detail")).toBe(true);
    expect(app.shows("id:profile-character-detail-name >> text:琴")).toBe(true);
    expect(app.shows("id:profile-character-detail-element >> text:元素")).toBe(true);
    expect(app.shows("id:profile-character-detail-element >> text:风 · 稀有度：5 星")).toBe(true);
    expect(app.shows("id:profile-character-detail-level >> text:等级")).toBe(true);
    expect(app.shows("id:profile-character-detail-level >> text:90 · 突破 6")).toBe(true);
    expect(app.shows("id:profile-character-detail-constellation >> text:命座")).toBe(true);
    expect(app.shows("id:profile-character-detail-constellation >> text:3")).toBe(true);
    expect(app.shows("id:profile-character-detail-talents >> text:天赋")).toBe(true);
    expect(app.shows("id:profile-character-detail-talents >> text:9/8/7")).toBe(true);
    expect(app.shows("id:profile-character-detail-artifact-goblet >> text:空之杯")).toBe(true);
    expect(app.shows("id:profile-character-detail-artifact-goblet >> text:深林的记忆")).toBe(true);
    expect(app.shows("id:profile-character-detail-artifact-flower >> text:空位")).toBe(true);
    expect(app.shows("id:profile-character-detail-presets")).toBe(false);
    await app.press("id:profile-character-detail-manage-presets");
    await app.waitFor("id:profile-character-detail-presets");
    expect(app.shows("id:profile-character-detail-preset-empty")).toBe(true);
    expect(app.texts()).toContain("暂无圣遗物预设");
    expect(app.texts()).toContain("新建圣遗物预设（代理未连接，只读）");
    await app.press("id:profile-tab-roster");
    await app.waitFor("id:profile-character-detail", { timeout: 12000 });
    await app.press("id:profile-character-detail-back");
    await app.waitFor("id:profile-roster-panel", { timeout: 12000 });
    expect(app.shows("id:profile-roster-panel")).toBe(true);
    expect(app.texts()).toContain("UID 800000001");
    expect(app.texts()).toContain("上次采集");
    expect(app.texts()).not.toContain("条目");
    await pressWhenReady(app, "id:nav-inventory");
    await waitForText(app, "武器 · 共 5 项 · 第 1/1 页 · 品质", 15000);
    expect(app.texts()).toContain("来源");
    expect(app.texts()).toContain("内置抓包");
    expect(app.texts()).not.toContain("格式 v3");
    expect(app.texts()).toContain("导入背包快照");
    expect(app.texts()).toContain("材料同步");
    expect(app.texts()).toContain("武器 · 共 5 项 · 第 1/1 页 · 品质");
    expect(app.texts().join("\n")).toContain("无锋剑");
    expect(app.texts().join("\n")).toContain("等级 20");
    expect(app.texts().join("\n")).toContain("风鹰剑");
    expect(app.texts().join("\n")).toContain("等级 90");
    await pressWhenReady(app, "id:inventory-weapon-link-dullblade-0");
    await app.waitFor("id:encyclopedia-detail-weapons-dullblade", { timeout: 12000 });
    expect(app.shows("id:encyclopedia-detail-weapons-dullblade")).toBe(true);
    await app.press("id:encyclopedia-detail-back");
    await app.waitFor("id:launcher-page-title >> text:背包仓库", { timeout: 12000 });
    expect(app.shows("id:launcher-page-title >> text:背包仓库")).toBe(true);
    expect(app.texts()).toContain("武器 · 共 5 项 · 第 1/1 页 · 品质");

    await pressWhenReady(app, "圣遗物");
    await waitForText(app, "圣遗物 · 共 5 项 · 第 1/1 页 · 品质", 12000);
    expect(app.texts()).toContain("圣遗物 · 共 5 项 · 第 1/1 页 · 品质");
    expect(app.texts().join("\n")).toContain("深林的记忆");
    expect(app.texts().join("\n")).toContain("空之杯 · 4 星 · +4");
    await pressWhenReady(app, "id:inventory-artifact-link-deepwoodmemories-0");
    await app.waitFor("id:encyclopedia-detail-artifact-sets-deepwoodmemories", {
      timeout: 12000,
    });
    expect(app.shows("id:encyclopedia-detail-artifact-sets-deepwoodmemories")).toBe(true);
    await app.press("id:encyclopedia-detail-back");
    await app.waitFor("id:launcher-page-title >> text:背包仓库", { timeout: 12000 });
    expect(app.shows("id:launcher-page-title >> text:背包仓库")).toBe(true);
    expect(app.texts()).toContain("圣遗物 · 共 5 项 · 第 1/1 页 · 品质");
    await pressWhenReady(app, "材料");
    await waitForText(app, "材料 · 共 6 项 · 第 1/1 页 · 品质", 12000);
    expect(app.texts()).toContain("材料 · 共 6 项 · 第 1/1 页 · 品质");
    expect(app.texts().join("\n")).toContain("原石");
    expect(app.texts().join("\n")).toContain("数量 19200");
    expect(app.texts().join("\n")).toContain("摩拉");
    expect(app.texts().join("\n")).toContain("数量 105000");
    expect(app.texts().join("\n")).toContain("沉重号角");
    expect(app.texts().join("\n")).toContain("数量 14");
    expect(app.texts().join("\n")).toContain("黑晶号角");
    expect(app.texts().join("\n")).toContain("数量 6");
    await pressWhenReady(app, "id:nav-achievements");
    await waitForText(app, "已完成 3 项", 15000);
    expect(app.texts().some(line => line.startsWith("已完成 3 项"))).toBe(true);
    await waitForText(app, "来源：内置抓包", 12000);
    expect(app.texts().some(line => line.includes("来源：内置抓包"))).toBe(true);
  },
  60000,
);

windowsTest(
  "explains a quiet listener before any game traffic arrives",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包无流量");
    await openNotificationCenter(app);
    await app.waitFor("内置抓包无流量：监听已启动，请从启动器进入游戏并完成登录。", {
      timeout: 12000,
    });
    await app.press("取消本次同步");
    await app.waitUntil(() => app.texts().some(line => line.includes("已取消本次同步")), {
      timeout: 12000,
    });
    await waitForText(app, "内置抓包关闭请求：1", 12000);
    expect(app.texts()).toContain("内置抓包关闭请求：1");
    await closeNotificationCenter(app);
  },
  60000,
);

windowsTest(
  "explains traffic that could not be decrypted",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包未解密");
    await openNotificationCenter(app);
    await app.waitFor("内置抓包未解密：已收到游戏流量，请确认使用国服官服客户端。", {
      timeout: 12000,
    });
    await app.press("取消本次同步");
    await app.waitUntil(() => app.texts().some(line => line.includes("已取消本次同步")), {
      timeout: 12000,
    });
    await waitForText(app, "内置抓包关闭请求：1", 12000);
    expect(app.texts()).toContain("内置抓包关闭请求：1");
    await closeNotificationCenter(app);
  },
  60000,
);

windowsTest(
  "reports denied elevation and still launches the game without capture",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包取消提权");
    await openNotificationCenter(app);
    await app.waitUntil(
      () =>
        app
          .texts()
          .some(line => line.includes("内置抓包监听未启动：已取消内置抓包管理员权限请求")),
      { timeout: 12000 },
    );
    await expectLaunchOnlyFallback(app);
  },
  60000,
);

windowsTest(
  "keeps previously saved categories when a later capture start fails",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包完整登录");
    await openNotificationCenter(app);
    await app.waitUntil(
      () => app.texts().some(line => line.includes("四类已收齐，本次同步已结束")),
      { timeout: 20000 },
    );
    await waitForText(app, "内置抓包关闭请求：1", 15000);
    expect(app.texts()).toContain("内置抓包关闭请求：1");
    await closeNotificationCenter(app);

    await app.press("模拟内置抓包取消提权");
    await pressWhenReady(app, "id:launcher-ordinary-launch");
    await dismissLaunchToast(app);
    await openNotificationCenter(app);
    await app.waitUntil(
      () =>
        app
          .texts()
          .some(line => line.includes("内置抓包监听未启动：已取消内置抓包管理员权限请求")),
      { timeout: 15000 },
    );
    await waitForText(app, "内置抓包启动请求：2", 12000);
    expect(app.texts()).toContain("内置抓包启动请求：2");
    expect(app.texts()).toContain("内置抓包关闭请求：1");
    await closeNotificationCenter(app);

    await reopenLauncher(app);
    await pressWhenReady(app, "id:nav-profile");
    await waitForText(app, "上次采集", 12000);
    expect(app.texts()).toContain("上次采集");
    expect(app.texts()).not.toContain("条目");
    await pressWhenReady(app, "id:nav-inventory");
    await waitForText(app, "武器 · 共 5 项 · 第 1/1 页 · 品质", 15000);
    expect(app.texts()).toContain("武器 · 共 5 项 · 第 1/1 页 · 品质");
    await pressWhenReady(app, "id:nav-achievements");
    await waitForText(app, "已完成 3 项", 15000);
    expect(app.texts().some(line => line.startsWith("已完成 3 项"))).toBe(true);
  },
  60000,
);

windowsTest(
  "reports a listener that never becomes ready and still launches the game",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包监听未就绪");
    await openNotificationCenter(app);
    await app.waitUntil(
      () =>
        app
          .texts()
          .some(line => line.includes("内置抓包监听未启动：内置抓包辅助进程在监听就绪前退出")),
      { timeout: 12000 },
    );
    await expectLaunchOnlyFallback(app);
  },
  60000,
);

windowsTest(
  "times out a listener that never becomes ready and still launches the game",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await app.press("模拟内置抓包等待提权");
    await confirmDirectory(app);
    await pressWhenReady(app, "id:launcher-ordinary-launch");
    await dismissLaunchToast(app);
    await openNotificationCenter(app);
    await app.waitFor("正在准备内置抓包监听", { timeout: 12000 });
    await app.waitUntil(
      () =>
        app.texts().some(line => line.includes("内置抓包监听未启动：等待监听就绪超过 15 秒")),
      { timeout: 25000 },
    );
    await expectLaunchOnlyFallback(app);
  },
  40000,
);

windowsTest(
  "keeps an ended session's categories until a new login replaces them",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包旧会话");
    await openNotificationCenter(app);
    await app.waitUntil(
      () => app.texts().some(line => line.includes("内置抓包未再收到数据，已结束本次同步")),
      { timeout: 15000 },
    );
    await waitForText(app, "部分结果：已保存 武器、圣遗物，角色、成就尚未收齐", 12000);
    expect(
      app.texts().some(line => line.includes("已同步 UID 800000001：角色 0，武器 5，圣遗物 5，成就 0")),
    ).toBe(true);
    expect(
      app.texts().some(line => line.includes("部分结果：已保存 武器、圣遗物，角色、成就尚未收齐")),
    ).toBe(true);
    expect(app.texts()).toContain("内置抓包关闭请求：1");
    await closeNotificationCenter(app);

    await reopenLauncher(app);
    await pressWhenReady(app, "id:nav-profile");
    await waitForText(app, "已拥有角色尚未同步", 12000);
    expect(app.texts()).toContain("已拥有角色尚未同步");
    await pressWhenReady(app, "id:nav-inventory");
    await waitForText(app, "武器 · 共 5 项 · 第 1/1 页 · 品质", 15000);
    expect(app.texts()).toContain("武器 · 共 5 项 · 第 1/1 页 · 品质");
    await pressWhenReady(app, "圣遗物");
    await waitForText(app, "圣遗物 · 共 5 项 · 第 1/1 页 · 品质", 12000);
    expect(app.texts()).toContain("圣遗物 · 共 5 项 · 第 1/1 页 · 品质");
    await pressWhenReady(app, "id:nav-achievements");
    await waitForText(app, "暂无成就进度", 15000);
    expect(app.texts()).toContain("暂无成就进度");

    await pressWhenReady(app, "首页");
    await app.waitFor("id:launcher-home", { timeout: 12000 });
    await pressWhenReady(app, "模拟内置抓包完整登录");
    await pressWhenReady(app, "id:launcher-ordinary-launch");
    await dismissLaunchToast(app);
    await openNotificationCenter(app);
    await app.waitUntil(
      () => app.texts().some(line => line.includes("四类已收齐，本次同步已结束")),
      { timeout: 20000 },
    );
    await waitForText(app, "内置抓包关闭请求：2", 15000);
    expect(
      app.texts().some(line => line.includes("已同步 UID 800000001：角色 3，武器 5，圣遗物 5，成就 3")),
    ).toBe(true);
    expect(app.texts()).toContain("内置抓包关闭请求：2");
    await closeNotificationCenter(app);

    await reopenLauncher(app);
    await pressWhenReady(app, "id:nav-profile");
    await waitForText(app, "上次采集", 12000);
    await waitForText(app, "UID 800000001", 12000);
    expect(app.texts()).toContain("UID 800000001");
    expect(app.texts()).toContain("上次采集");
    expect(app.texts()).not.toContain("条目");
    await pressWhenReady(app, "id:nav-inventory");
    await waitForText(app, "武器 · 共 5 项 · 第 1/1 页 · 品质", 15000);
    expect(app.texts()).toContain("武器 · 共 5 项 · 第 1/1 页 · 品质");
    await pressWhenReady(app, "id:nav-achievements");
    await waitForText(app, "已完成 3 项", 15000);
    expect(app.texts().some(line => line.startsWith("已完成 3 项"))).toBe(true);
  },
  60000,
);

windowsTest(
  "saves each arrived category before a cancel and keeps it after reopening",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包在角色前暂停");
    await openNotificationCenter(app);
    await app.waitUntil(
      () => app.texts().some(line => line.includes("正在同步 UID 800000001：角色 0，武器 5，圣遗物 5，成就 0")),
      { timeout: 15000 },
    );
    await waitForText(app, "打开一次游戏内成就界面", 12000);
    await app.waitFor("id:notification-sync-chip-uid >> text:UID 已识别", {
      timeout: 12000,
    });
    await app.waitFor("id:notification-sync-chip-inventory >> text:背包仓库", {
      timeout: 12000,
    });
    expect(app.texts().some(line => line.includes("打开一次游戏内成就界面"))).toBe(true);
    expect(app.shows("id:notification-sync-chip-uid >> text:UID 已识别")).toBe(true);
    expect(app.shows("id:notification-sync-chip-inventory >> text:背包仓库")).toBe(true);
    await app.press("取消本次同步");
    await app.waitUntil(() => app.texts().some(line => line.includes("已取消本次同步")), {
      timeout: 15000,
    });
    await waitForText(app, "部分结果：已保存 武器、圣遗物，角色、成就尚未收齐", 12000);
    expect(
      app.texts().some(line => line.includes("已同步 UID 800000001：角色 0，武器 5，圣遗物 5，成就 0")),
    ).toBe(true);
    expect(
      app.texts().some(line => line.includes("部分结果：已保存 武器、圣遗物，角色、成就尚未收齐")),
    ).toBe(true);
    expect(app.texts()).toContain("内置抓包关闭请求：1");
    await closeNotificationCenter(app);

    await reopenLauncher(app);
    await pressWhenReady(app, "id:nav-profile");
    await waitForText(app, "已拥有角色尚未同步", 12000);
    expect(app.texts()).toContain("已拥有角色尚未同步");
    await pressWhenReady(app, "id:nav-inventory");
    await waitForText(app, "武器 · 共 5 项 · 第 1/1 页 · 品质", 15000);
    expect(app.texts()).toContain("武器 · 共 5 项 · 第 1/1 页 · 品质");
    await pressWhenReady(app, "id:nav-achievements");
    await waitForText(app, "暂无成就进度", 15000);
    expect(app.texts()).toContain("暂无成就进度");
  },
  60000,
);

windowsTest(
  "keeps the categories saved so far when the game exits during sync",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包在角色前暂停");
    await openNotificationCenter(app);
    await app.waitUntil(
      () => app.texts().some(line => line.includes("正在同步 UID 800000001：角色 0，武器 5，圣遗物 5，成就 0")),
      { timeout: 15000 },
    );
    await closeNotificationCenter(app);
    await app.press("模拟游戏进程退出");
    await openNotificationCenter(app);
    await app.waitUntil(() => app.texts().some(line => line.includes("游戏已退出，已结束本次同步")), {
      timeout: 15000,
    });
    await waitForText(app, "部分结果：已保存 武器、圣遗物，角色、成就尚未收齐", 12000);
    expect(
      app.texts().some(line => line.includes("部分结果：已保存 武器、圣遗物，角色、成就尚未收齐")),
    ).toBe(true);
    expect(app.texts()).toContain("内置抓包关闭请求：1");
    await closeNotificationCenter(app);

    await reopenLauncher(app);
    await pressWhenReady(app, "id:nav-profile");
    await waitForText(app, "已拥有角色尚未同步", 12000);
    expect(app.texts()).toContain("已拥有角色尚未同步");
    await pressWhenReady(app, "id:nav-inventory");
    await waitForText(app, "武器 · 共 5 项 · 第 1/1 页 · 品质", 15000);
    expect(app.texts()).toContain("武器 · 共 5 项 · 第 1/1 页 · 品质");
  },
  60000,
);

windowsTest(
  "shows known and unknown inventory chains with history and encyclopedia return",
  async () => {
    const app = await openCaptureApp();
    await app.press("id:nav-account");
    await app.waitFor("id:launcher-page-title >> text:账号管理", { timeout: 12000 });
    await waitForGone(app, "id:account-loading", 12000);
    await app.waitFor("id:account-overview-empty", { timeout: 12000 });
    if (!app.shows("id:game-uid")) {
      if (app.shows("id:account-overview-empty")) {
        await app.press("id:account-empty-create");
        await app.waitFor("id:game-uid", { timeout: 12000 });
      } else {
        await app.press("id:account-uid-switcher-toggle");
        await app.waitFor("id:game-uid", { timeout: 12000 });
      }
    }
    await app.type("game-uid", "123456789");
    await app.press("id:account-create-uid");
    await app.waitUntil(() => app.shows("id:account-active-uid >> text:UID 123456789"), {
      timeout: 12000,
    });
    await app.press("id:fixture-seed-inventory");
    await waitForText(app, "已写入背包历史样本", 12000);
    await reopenLauncher(app);
    await pressWhenReady(app, "id:nav-inventory");
    await waitForText(app, "未识别的物品", 15000);
    await waitForText(app, "暂无对应资料", 12000);
    expect(app.texts()).toContain("来源");
    expect(app.texts()).toContain("内置抓包");
    expect(app.texts()).not.toContain("格式 v3");
    expect(app.texts().join("\n")).toContain("未识别的物品");
    expect(app.texts().join("\n")).toContain("等级 1");
    expect(app.texts()).toContain("暂无对应资料");
    expect(app.texts().join("\n")).not.toContain("查看未识别的物品资料");

    await pressWhenReady(app, "材料");
    await app.waitFor("id:inventory-material-link-mora-0", { timeout: 12000 });
    expect(app.texts()).toContain("摩拉");
    expect(app.texts()).toContain("数量 500");
    expect(app.texts()).toContain("未识别的物品");
    expect(app.texts()).toContain("数量 1");
    expect(app.texts()).toContain("暂无对应资料");
    await pressWhenReady(app, "id:inventory-material-link-mora-0");
    await app.waitFor("id:encyclopedia-detail-materials-mora", { timeout: 12000 });
    expect(app.shows("id:encyclopedia-detail-materials-mora")).toBe(true);
    await app.press("id:encyclopedia-detail-back");
    await app.waitFor("id:launcher-page-title >> text:背包仓库", { timeout: 12000 });
    expect(app.shows("id:launcher-page-title >> text:背包仓库")).toBe(true);
    expect(app.texts()).toContain("材料 · 共 2 项 · 第 1/1 页 · 品质");

    await pressWhenReady(app, "背包快照历史");
    await waitForText(app, "旧快照：2026-12-04 08:00（UTC+8） · 内置抓包 · 武器", 12000);
    expect(app.texts()).toContain(
      "旧快照：2026-12-04 08:00（UTC+8） · 内置抓包 · 武器",
    );
  },
  60000,
);

windowsTest(
  "starts the game while capture prepares, reports a launch failure, and runs one sync per launch",
  async () => {
    const app = await openCaptureApp();
    await app.press("内置抓包模");
    await app.press("模拟内置抓包等待提权");
    await confirmDirectory(app);
    await pressWhenReady(app, "id:launcher-ordinary-launch");
    await dismissLaunchToast(app);
    await openNotificationCenter(app);
    await app.waitFor("正在准备内置抓包监听", { timeout: 12000 });
    await pressWhenReady(app, "直接启动游戏");
    await app.waitFor("已跳过本次同步", { timeout: 12000 });
    await app.waitFor("请求启动：D:/原神", { timeout: 12000 });
    await waitForText(app, "内置抓包关闭请求：0", 12000);
    expect(app.texts()).toContain("内置抓包启动请求：1");
    expect(app.texts()).toContain("内置抓包关闭请求：0");
    await closeNotificationCenter(app);

    await pressWhenReady(app, "模拟内置抓包完整登录");
    await pressWhenReady(app, "模拟系统启动失败");
    await pressWhenReady(app, "id:launcher-ordinary-launch");
    await dismissLaunchToast(app);
    await openNotificationCenter(app);
    await app.waitFor("启动失败：系统拒绝启动", { timeout: 12000 });
    await app.waitFor("游戏启动失败，已结束本次同步", { timeout: 12000 });
    await waitForText(app, "内置抓包关闭请求：1", 12000);
    expect(app.texts()).toContain("内置抓包关闭请求：1");
    await closeNotificationCenter(app);
  },
  60000,
);
