import { expect, open, test } from "nsh/test";
import { platform } from "process";

const windowsTest = platform === "windows" ? test : test.skip;

async function launchFrom(app: Awaited<ReturnType<typeof open>>, scenario: string) {
  await app.press(scenario);
  await app.press("选择：D:/原神");
  await app.press("确认保存目录");
  await app.press("普通启动");
}

windowsTest(
  "replays a complete login, saves the four categories, and stops by itself",
  async () => {
    const app = await open(".", { width: 1100, height: 1000 });
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包完整登录");
    await app.waitUntil(() =>
      app
        .texts()
        .some(line => line.includes("已同步 UID 800000001：角色 3，武器 5，圣遗物 5，成就 3；更新时间")),
    );
    await app.waitUntil(() => app.texts().some(line => line.includes("四类已收齐，本次同步已结束")));
    expect(app.texts()).toContain("请求启动：D:/原神");
    expect(app.texts()).toContain("内置抓包启动请求：1");
    expect(app.texts()).toContain("内置抓包关闭请求：1");

    await app.press("重新打开启动器");
    await app.press("角色资料");
    expect(app.texts()).toContain("当前游戏 UID：800000001");
    expect(app.texts()).toContain("角色记录：3 条");
    expect(app.texts()).toContain("Jean · 等级 90 · 突破 6 · 命座 3 · 天赋 9/8/7");
    await app.press("背包仓库");
    expect(app.texts()).toContain("武器 · 共 5 项 · 第 1/1 页");
    await app.press("圣遗物");
    expect(app.texts()).toContain("圣遗物 · 共 5 项 · 第 1/1 页");
    await app.press("成就管理");
    expect(app.texts().some(line => line.startsWith("已完成 3 项"))).toBe(true);
  },
  60000,
);

windowsTest(
  "saves each arrived category before a cancel and keeps it after reopening",
  async () => {
    const app = await open(".", { width: 1100, height: 1000 });
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包在角色前暂停");
    await app.waitFor("正在同步 UID 800000001：角色 0，武器 5，圣遗物 5，成就 0");
    await app.press("取消本次同步");
    await app.waitUntil(() => app.texts().some(line => line.includes("已取消本次同步")));
    expect(
      app.texts().some(line => line.includes("已同步 UID 800000001：角色 0，武器 5，圣遗物 5，成就 0")),
    ).toBe(true);
    expect(app.texts()).toContain("内置抓包关闭请求：1");

    await app.press("重新打开启动器");
    await app.press("角色资料");
    expect(app.texts()).toContain("已拥有角色尚未同步");
    await app.press("背包仓库");
    expect(app.texts()).toContain("武器 · 共 5 项 · 第 1/1 页");
    await app.press("成就管理");
    expect(app.texts()).toContain("暂无成就进度");
  },
  60000,
);

windowsTest(
  "keeps the categories saved so far when the game exits during sync",
  async () => {
    const app = await open(".", { width: 1100, height: 1000 });
    await app.press("内置抓包模");
    await launchFrom(app, "模拟内置抓包在角色前暂停");
    await app.waitFor("正在同步 UID 800000001：角色 0，武器 5，圣遗物 5，成就 0");
    await app.press("模拟游戏进程退出");
    await app.waitUntil(() => app.texts().some(line => line.includes("游戏已退出，已结束本次同步")));
    expect(app.texts()).toContain("内置抓包关闭请求：1");

    await app.press("重新打开启动器");
    await app.press("角色资料");
    expect(app.texts()).toContain("已拥有角色尚未同步");
    await app.press("背包仓库");
    expect(app.texts()).toContain("武器 · 共 5 项 · 第 1/1 页");
  },
  60000,
);

windowsTest(
  "starts the game while capture prepares, reports a launch failure, and runs one sync per launch",
  async () => {
    const app = await open(".", { width: 1100, height: 1000 });
    await app.press("内置抓包模");
    await app.press("模拟内置抓包等待提权");
    await app.press("选择：D:/原神");
    await app.press("确认保存目录");
    await app.press("普通启动");
    await app.waitFor("正在准备内置抓包监听");
    await app.press("普通启动");
    expect(app.texts()).not.toContain("请求启动：D:/原神");
    await app.press("直接启动游戏");
    await app.waitFor("已跳过本次同步");
    await app.waitFor("请求启动：D:/原神");
    expect(app.texts()).toContain("内置抓包启动请求：1");
    expect(app.texts()).toContain("内置抓包关闭请求：0");

    await app.press("模拟内置抓包完整登录");
    await app.press("模拟系统启动失败");
    await app.press("普通启动");
    await app.waitFor("启动失败：系统拒绝启动");
    await app.waitFor("游戏启动失败，已结束本次同步");
    expect(app.texts()).toContain("内置抓包关闭请求：1");
  },
  60000,
);
