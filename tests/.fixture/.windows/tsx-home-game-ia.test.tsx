// Real Windows window contract for the Home / Game Management responsibility
// split: empty Home keeps a single primary picker, install tasks live on Game
// Management, and running tasks surface as a read-only Home summary with a
// route back to Game Management.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../../ui/design/tokens";

test("empty Home keeps one primary picker and Game Management owns fresh install controls", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
  });
  await app.press("模拟未自动发现安装");
  await app.press("重新打开启动器");
  await app.waitFor("id:home-empty-pick");
  expect(app.texts()).toContain("未找到游戏。可选择已有游戏目录，或在游戏管理下载国服官服。");
  expect(app.shows("id:home-empty-pick")).toBe(true);
  expect(app.shows("id:home-empty-install")).toBe(true);
  expect(app.shows("id:launcher-home >> text:下载安装")).toBe(false);
  expect(app.shows("id:launcher-home >> text:管理游戏")).toBe(false);
  expect(app.shows("id:launcher-page-title >> text:游戏管理")).toBe(false);
  expect(app.shows("id:launcher-page-title >> text:首页")).toBe(true);
  expect(app.viewStyle("id:home-empty-pick")?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.primaryBg}ff`,
  );
  // Account management stays on the bottom account card instead of the main nav list.
  expect(app.shows("id:launcher-sidebar-bottom >> id:nav-account")).toBe(true);
  expect(app.shows("id:launcher-sidebar-nav >> id:nav-account")).toBe(false);

  await app.press("id:home-empty-install");
  await app.waitFor("id:game-first-use");
  expect(app.shows("id:launcher-page-title >> text:游戏管理")).toBe(true);
  expect(app.shows("id:game-first-use-locate >> text:定位已有游戏目录")).toBe(true);
  expect(app.shows("id:game-first-use-download >> text:全新下载国服官服")).toBe(true);
  expect(app.shows("id:playtime-section")).toBe(false);
  expect(app.shows("id:game-maintenance")).toBe(false);
  await app.press("id:game-first-use-download");
  await app.waitFor("id:game-install-fresh-content");
  expect(app.shows("id:game-install-fresh-content >> text:下载国服官服")).toBe(true);
  expect(app.shows("id:game-install-fresh-content >> text:选择安装位置")).toBe(true);

  await app.press("id:nav-home");
  expect(app.shows("id:home-task-summary")).toBe(false);
  expect(app.shows("id:home-empty-pick")).toBe(true);
});

test("routes installation task actions from Home's read-only summary to Game Management", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
  });
  await app.press("模拟安装已移除");
  await app.press("重新打开启动器");
  await app.press("id:home-empty-install");
  await app.press("id:game-first-use-download");
  await app.waitFor("id:game-install-fresh-content");
  await app.press("选择安装位置");
  await app.waitFor("开始下载");
  await app.press("开始下载");
  await app.press("id:nav-home");
  await app.waitFor("id:home-task-summary");
  await app.waitFor("已写入 1%（1 B / 100 B）");
  expect(app.shows("id:home-task-summary-title")).toBe(true);
  expect(app.texts()).toContain("下载国服官服");
  expect(app.shows("id:home-task-summary-game")).toBe(true);
  expect(app.texts()).toContain("前往游戏管理");
  expect(app.shows("id:launcher-home >> text:暂停下载")).toBe(false);
  expect(app.shows("id:launcher-home >> text:继续下载")).toBe(false);

  await app.press("id:home-task-summary-game");
  await app.waitFor("id:launcher-page-title >> text:游戏管理");
  await app.waitFor("id:game-install-fresh-content >> text:暂停下载");
  expect(app.shows("id:game-install-fresh-content >> text:暂停下载")).toBe(true);

  await app.press("模拟下载完成");
  await app.press("id:nav-home");
  await app.waitFor("id:home-task-summary");
  expect(app.shows("id:home-task-summary-title")).toBe(true);
  expect(app.texts()).toContain("下载国服官服");
  await app.press("id:nav-account");
  expect(app.shows("id:launcher-page-title >> text:账号管理")).toBe(true);
}, 60000);

test("shows an update summary on Home without update controls when elevation is required", async () => {
  const app = await open("../App.tsx", {
    width: 1920,
    height: 1280,
    colorScheme: "light",
  });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await app.press("确认保存目录");
  await app.press("重新打开启动器");
  await app.press("游戏管理");
  await app.waitFor("id:game-update-task-card");
  await app.press("模拟修复需要管理员权限");
  await app.press("检查并更新");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("当前目录需要管理员权限才能更新")),
  );
  await app.press("id:nav-home");
  await app.waitFor("id:home-task-summary");
  expect(app.shows("id:home-task-summary-title")).toBe(true);
  expect(app.texts()).toContain("增量更新");
  expect(app.shows("id:launcher-home >> text:以管理员身份重启启动器")).toBe(false);
  await app.press("id:home-task-summary-game");
  await app.waitFor("id:launcher-page-title >> text:游戏管理");
  expect(app.shows("id:game-elevation-restart")).toBe(true);
  expect(app.shows("id:game-elevation-restart >> text:以管理员身份重启启动器")).toBe(true);
}, 60000);
