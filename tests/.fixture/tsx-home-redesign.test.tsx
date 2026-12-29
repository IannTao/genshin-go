// Headless TSX contracts for Home layout and interactions: launch bar, 60:40
// daily note + daily sign-in main row, three-column bottom band, task progress,
// home sign-in actions, live UID counts and the topbar notification center.
import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { DARK, LIGHT } from "../../ui/design/tokens";
import {
  closeNotificationCenter,
  confirmDirectory,
  openAccountPage,
  openHomePage,
  openNotificationCenter,
  pressWhenReady,
  waitForText,
} from "./ui-test-helpers";

const windowsTest = platform === "windows" ? test : test.skip;

type TestApp = Awaited<ReturnType<typeof open>>;

function requiredLayout(app: TestApp, selector: string) {
  const layout = app.layout(selector);
  if (!layout) throw new Error(`layout missing: ${selector}`);
  return layout;
}

test("renders the text launch bar, 60:40 daily focus row and three-column bottom band without any banner image", async () => {
  const app = await open(".", { width: 1920, height: 1280, colorScheme: "light" });
  expect(app.shows("id:home-launch-bar")).toBe(true);
  await app.waitFor("id:home-launch-bar");
  expect(app.shows("id:home-launch-info")).toBe(true);
  expect(app.shows("id:launcher-home-hero")).toBe(false);
  expect(app.shows("id:launcher-home-landscape")).toBe(false);
  expect(app.shows("id:home-install-row")).toBe(false);
  expect(app.shows("id:home-library >> text:游戏资料库")).toBe(true);
  expect(app.shows("id:launcher-page-title >> text:管理游戏")).toBe(false);
  expect(app.texts()).toContain("Windows · 国服官服");

  const launch = requiredLayout(app, "id:home-launch-bar");
  const daily = requiredLayout(app, "id:home-daily-note-card");
  const signin = requiredLayout(app, "id:home-signin-card");
  const playtime = requiredLayout(app, "id:home-playtime-card");
  const space = requiredLayout(app, "id:home-current-space-card");
  const preset = requiredLayout(app, "id:home-preset-card");
  expect(launch.y + launch.height).toBeLessThanOrEqual(daily.y + 0.5);
  expect(Math.abs(daily.y - signin.y)).toBeLessThanOrEqual(1.5);
  expect(signin.x).toBeGreaterThanOrEqual(daily.x + daily.width - 0.5);
  const dailyRatio = daily.width / (daily.width + signin.width);
  expect(Math.abs(dailyRatio - 0.6)).toBeLessThanOrEqual(0.03);
  expect(playtime.y).toBeGreaterThanOrEqual(Math.max(daily.y + daily.height, signin.y + signin.height) - 0.5);
  expect(Math.abs(playtime.y - space.y)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(space.y - preset.y)).toBeLessThanOrEqual(1.5);
  expect(space.x).toBeGreaterThanOrEqual(playtime.x + playtime.width - 0.5);
  expect(preset.x).toBeGreaterThanOrEqual(space.x + space.width - 0.5);
  expect(Math.abs(playtime.height - space.height)).toBeLessThanOrEqual(1.5);
  expect(Math.abs(space.height - preset.height)).toBeLessThanOrEqual(1.5);

  // Unbound daily note empty state keeps one primary CTA and hides refresh/detail.
  expect(app.shows("id:home-note-unbound >> text:尚未绑定米哈游账号")).toBe(true);
  expect(app.shows("id:home-note-bind >> text:前往扫码绑定")).toBe(true);
  expect(app.shows("id:home-note-refresh")).toBe(false);
  expect(app.shows("id:home-note-more")).toBe(false);
  expect(app.shows("id:home-note-lixing")).toBe(false);

  // Directory state lives in the launch bar metadata row (H-06).
  await confirmDirectory(app);
  expect(app.shows("id:home-launch-status >> text:已就绪")).toBe(true);
  expect(app.texts().some(line => line.includes("D:/原神"))).toBe(true);
  expect(app.shows("id:home-directory-change >> text:更改")).toBe(true);
  expect(app.shows("id:home-manage-game >> text:管理游戏")).toBe(true);
  expect(app.shows("id:home-preset-auto-wear")).toBe(true);

  // H-06: the change link sits inline right after the path, not at the far
  // right edge before the launch actions.
  const directoryValue = requiredLayout(app, "id:home-launch-directory-value");
  const directoryChange = requiredLayout(app, "id:home-directory-change");
  const launchActions = requiredLayout(app, "id:home-launch-actions");
  const directoryGap = directoryChange.x - (directoryValue.x + directoryValue.width);
  expect(directoryGap).toBeGreaterThanOrEqual(0);
  expect(directoryGap).toBeLessThanOrEqual(8);
  expect(
    Math.abs(
      directoryValue.y + directoryValue.height / 2 -
        (directoryChange.y + directoryChange.height / 2),
    ),
  ).toBeLessThanOrEqual(3);
  expect(directoryChange.height).toBeGreaterThanOrEqual(21);
  expect(directoryChange.height).toBeLessThanOrEqual(24);
  expect(directoryValue.width).toBeLessThanOrEqual(560.5);
  expect(directoryChange.x + directoryChange.width).toBeLessThan(launchActions.x - 100);

  // H-08 playtime band shows three tabular metrics and routes to history.
  expect(app.shows("id:home-playtime-total >> text:累计")).toBe(true);
  expect(app.shows("id:home-playtime-today >> text:今日")).toBe(true);
  expect(app.shows("id:home-playtime-week >> text:近 7 日")).toBe(true);

  await app.press("id:home-playtime-summary");
  await app.waitFor("id:launcher-page-title >> text:游戏管理");
  await openHomePage(app);
  await pressWhenReady(app, "id:home-library");
  await app.waitFor("id:launcher-page-title >> text:游戏资料库");
});

test("caps the long directory path at 560px and keeps the change link clear of launch actions when narrow", async () => {
  const app = await open(".", { width: 1920, height: 1280, colorScheme: "light" });
  await app.press("模拟仅发现一处安装");
  await app.press("重新打开启动器");
  await pressWhenReady(app, "确认保存目录");
  await app.waitFor("id:launcher-ordinary-launch");
  await app.waitFor("id:home-directory-change");
  const longPath = String.raw`D:\Games\原神中文目录\GenshinImpactInstallationWithALongFolderName\Genshin Impact Game`;
  expect(app.texts()).toContain(longPath);

  const wideValue = requiredLayout(app, "id:home-launch-directory-value");
  const wideChange = requiredLayout(app, "id:home-directory-change");
  const wideActions = requiredLayout(app, "id:home-launch-actions");
  const wideGap = wideChange.x - (wideValue.x + wideValue.width);
  expect(wideValue.width).toBeLessThanOrEqual(560.5);
  expect(wideGap).toBeGreaterThanOrEqual(0);
  expect(wideGap).toBeLessThanOrEqual(8);
  expect(wideChange.x + wideChange.width).toBeLessThan(wideActions.x - 100);

  await app.setViewport(760, 1280);
  await app.wait(120);
  const launch = requiredLayout(app, "id:home-launch-bar");
  const value = requiredLayout(app, "id:home-launch-directory-value");
  const change = requiredLayout(app, "id:home-directory-change");
  const actions = requiredLayout(app, "id:home-launch-actions");
  const launchButton = requiredLayout(app, "id:launcher-ordinary-launch");
  const manageButton = requiredLayout(app, "id:home-manage-game");
  expect(value.width).toBeLessThanOrEqual(560.5);
  expect(change.x).toBeGreaterThanOrEqual(value.x + value.width - 0.5);
  const narrowGap = change.x - (value.x + value.width);
  expect(narrowGap).toBeGreaterThanOrEqual(0);
  expect(narrowGap).toBeLessThanOrEqual(8);
  expect(change.x + change.width).toBeLessThanOrEqual(launch.x + launch.width + 0.5);
  const overlapsActions =
    change.x < actions.x + actions.width - 0.5 &&
    actions.x < change.x + change.width - 0.5 &&
    change.y < actions.y + actions.height - 0.5 &&
    actions.y < change.y + change.height - 0.5;
  expect(overlapsActions).toBe(false);
  expect(launchButton.width).toBeGreaterThan(0);
  expect(manageButton.width).toBeGreaterThan(0);
  expect(manageButton.x + manageButton.width).toBeLessThanOrEqual(760.5);
});

test("collapses the daily focus row and three-column band into one column in the minimum width", async () => {
  const app = await open(".", { width: 760, height: 2000 });
  const daily = requiredLayout(app, "id:home-daily-note-card");
  const signin = requiredLayout(app, "id:home-signin-card");
  const playtime = requiredLayout(app, "id:home-playtime-card");
  const space = requiredLayout(app, "id:home-current-space-card");
  const preset = requiredLayout(app, "id:home-preset-card");
  expect(signin.y).toBeGreaterThanOrEqual(daily.y + daily.height - 0.5);
  expect(playtime.y).toBeGreaterThanOrEqual(signin.y + signin.height - 0.5);
  expect(space.y).toBeGreaterThanOrEqual(playtime.y + playtime.height - 0.5);
  expect(preset.y).toBeGreaterThanOrEqual(space.y + space.height - 0.5);
  expect(Math.abs(signin.x - daily.x)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(playtime.x - daily.x)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(space.x - daily.x)).toBeLessThanOrEqual(0.5);
});

test("shows deterministic task progress, home sign-in quick action and empty states", async () => {
  const app = await open(".", { width: 1440, height: 1000 });
  // Empty home keeps clear reasons and one next action per card.
  await app.waitFor("id:home-signin-unbound >> text:尚未绑定米哈游账号");
  expect(app.shows("id:home-signin-bind >> text:前往扫码绑定")).toBe(true);
  expect(app.shows("id:home-current-space-empty >> text:尚未选择游戏 UID")).toBe(true);
  expect(app.shows("id:home-space-select-uid >> text:创建或选择 UID")).toBe(true);
  await app.press("id:home-signin-bind");
  await app.waitFor("id:launcher-page-title >> text:账号管理");
  await openHomePage(app);

  await confirmDirectory(app);
  await app.press("id:nav-game");
  await app.waitFor("id:game-maintenance");
  await app.press("id:game-install-fresh-toggle");
  await app.waitFor("id:game-install-fresh-content");
  await app.press("选择安装位置");
  await app.waitFor("开始下载", { timeout: 12000 });
  await app.press("开始下载");
  await openHomePage(app);
  await app.waitFor("id:home-task-summary");
  await app.waitFor("已写入 1%（1 B / 100 B）", { timeout: 12000 });
  expect(app.accessibility("id:home-task-summary-progress-bar")?.role).toBe("progressbar");
  expect(app.shows("id:home-task-summary-progress-bar-fill")).toBe(true);
  expect(app.texts()).toContain("已写入 1%（1 B / 100 B）");
  expect(app.shows("id:launcher-home >> text:暂停下载")).toBe(false);

  // Bind an account, disable automatic game sign-in and cross a day so Home
  // offers the one-click manual sign-in action in place.
  await openAccountPage(app);
  await app.press("模拟扫码确认");
  await pressWhenReady(app, "id:account-empty-scan");
  await app.waitFor("id:account-scan-dialog");
  await waitForText(app, "今日已签到", 15000);
  await pressWhenReady(app, "id:game-sign-in-auto-switch");
  await app.waitFor("id:game-sign-in-card-auto-row >> text:已关闭", {
    timeout: 12000,
  });
  await app.press("模拟签到跨日");
  await app.waitUntil(() => app.texts().includes("签到请求次数：2"), {
    timeout: 12000,
  });
  await app.waitFor("社区签到：已签到", { timeout: 12000 });
  await openHomePage(app);
  await app.waitFor("id:home-signin-game-quick", { timeout: 12000 });
  expect(app.shows("id:home-signin-game-quick >> text:立即游戏签到")).toBe(true);
  await app.press("id:home-signin-game-quick");
  await app.waitUntil(() => app.texts().includes("游戏签到请求次数：2"), {
    timeout: 12000,
  });
  await app.waitFor("id:home-signin-badge >> text:双项已签到", {
    timeout: 12000,
  });
  // A signed game row keeps the community failure retry available on Home.
  await openAccountPage(app);
  await app.press("模拟签到网络失败");
  await app.press("模拟签到跨日");
  await app.waitFor("社区签到：失败，无法连接米游社", { timeout: 12000 });
  await openHomePage(app);
  await app.waitFor("id:home-signin-badge >> text:签到异常", {
    timeout: 12000,
  });
  await app.waitFor("id:home-signin-community-quick >> text:重试社区签到", {
    timeout: 12000,
  });
  await app.press("模拟签到状态已确认领取");
  await app.press("id:home-signin-community-quick");
  await app.waitFor("id:home-signin-badge >> text:部分已签到", {
    timeout: 12000,
  });
  await app.press("id:home-signin-game-quick");
  await app.waitFor("id:home-signin-badge >> text:双项已签到", {
    timeout: 12000,
  });
});

windowsTest("projects live UID counts into the data space quadrant and routes four quick tiles", async () => {
  const app = await open(".", { width: 1440, height: 1000 });
  await confirmDirectory(app);
  await app.press("内置抓包模");
  await app.press("模拟内置抓包完整登录");
  await app.press("id:launcher-ordinary-launch");
  await openNotificationCenter(app);
  await app.waitUntil(() => app.texts().some(line => line.includes("四类已收齐，本次同步已结束")));
  await closeNotificationCenter(app);

  await app.waitFor("id:home-current-space-title", { timeout: 12000 });
  expect(app.accessibility("id:home-current-space-title")?.name).toBe("UID 800000001");
  await app.waitFor("id:home-current-space-badge >> text:1 个本地空间", {
    timeout: 12000,
  });
  await app.waitFor("id:home-space-tile-profile >> text:3 名", {
    timeout: 12000,
  });
  await app.waitFor("id:home-space-tile-wishes >> text:0 抽", {
    timeout: 12000,
  });
  await app.waitFor("id:home-space-tile-inventory >> text:10 件", {
    timeout: 12000,
  });
  await app.waitFor("id:home-space-tile-achievements >> text:3 项", {
    timeout: 12000,
  });

  await pressWhenReady(app, "id:home-space-tile-profile");
  await app.waitFor("id:launcher-page-title >> text:已拥有角色");
  await openHomePage(app);
  await pressWhenReady(app, "id:home-space-tile-wishes");
  await app.waitFor("id:launcher-page-title >> text:祈愿分析");
  await openHomePage(app);
  await pressWhenReady(app, "id:home-space-tile-inventory");
  await app.waitFor("id:launcher-page-title >> text:背包仓库");
  await openHomePage(app);
  await pressWhenReady(app, "id:home-space-tile-achievements");
  await app.waitFor("id:launcher-page-title >> text:成就管理");
  await openHomePage(app);
});

windowsTest("launch lights the topbar badge and toast without auto-opening the notification center", async () => {
  const app = await open(".", { width: 1920, height: 1280, colorScheme: "light" });
  await confirmDirectory(app);
  await app.press("内置抓包模");
  await app.press("模拟内置抓包在角色前暂停");
  expect(app.shows("id:launcher-notifications-badge")).toBe(false);
  expect(app.shows("id:launcher-notification-center")).toBe(false);

  await app.press("id:launcher-ordinary-launch");
  await app.waitFor("id:home-launch-toast");
  expect(app.shows("id:home-launch-toast-open >> text:展开查看")).toBe(true);
  expect(app.shows("id:launcher-notification-center")).toBe(false);
  expect(app.shows("id:launcher-notifications-toggle")).toBe(true);
  expect(
    app.accessibility("id:launcher-notifications-toggle")?.name,
  ).toBe("通知中心");
  await app.waitFor("id:launcher-notifications-badge");

  // The toast action expands the center manually and dismisses the toast.
  await app.press("id:home-launch-toast-open");
  await app.waitFor("id:launcher-notification-center");
  expect(app.shows("id:home-launch-toast")).toBe(false);
  await app.waitUntil(
    () => app.shows("id:notification-center-live >> text:游戏已启动 · 内置抓包同步中"),
    { timeout: 12000 },
  );
  await app.waitFor("id:notification-sync-chip-uid >> text:UID 已识别", {
    timeout: 12000,
  });
  await app.waitFor("id:notification-sync-chip-inventory >> text:背包仓库", {
    timeout: 12000,
  });
  await app.waitFor("id:notification-sync-chip-roster >> text:已拥有角色", {
    timeout: 12000,
  });
  await app.waitFor("id:notification-sync-chip-achievements >> text:成就进度", {
    timeout: 12000,
  });
  // Sync progress chips use the shared StatusChip/PillBadge primitive: 24px
  // positive CARD surface + 1px BORDER, capsule radius, 12px/500 ink label.
  const syncChip = requiredLayout(app, "id:notification-sync-chip-uid");
  expect(syncChip.height).toBe(24);
  const syncChipStyle = app.viewStyle("id:notification-sync-chip-uid");
  expect(syncChipStyle?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.card.toLowerCase()}ff`,
  );
  expect(
    syncChipStyle?.borderColors?.every(
      (color) => color.toLowerCase() === `${LIGHT.border.toLowerCase()}ff`,
    ),
  ).toBe(true);
  expect(syncChipStyle?.borderWidths?.every((width) => width === 1)).toBe(true);
  expect(syncChipStyle?.cornerRadii?.every((radius) => radius === 999)).toBe(true);
  const syncChipText = app.spanStyle(
    "id:notification-sync-chip-uid >> text:UID 已识别",
  );
  expect(syncChipText.fontSize).toBe(12);
  expect(syncChipText.fontWeight).toBe(500);
  expect(syncChipText.color.toLowerCase()).toBe(`${LIGHT.ink.toLowerCase()}ff`);
  for (const [testID, label] of [
    ["notification-sync-chip-roster", "已拥有角色"],
    ["notification-sync-chip-inventory", "背包仓库"],
    ["notification-sync-chip-achievements", "成就进度"],
  ]) {
    expect(app.shows(`id:${testID} >> text:${label}`)).toBe(true);
    expect(requiredLayout(app, `id:${testID}`).height).toBe(24);
  }
  await app.setColorScheme("dark");
  await app.wait(120);
  expect(
    app.viewStyle("id:notification-sync-chip-uid")?.backgroundColor?.toLowerCase(),
  ).toBe(`${DARK.card.toLowerCase()}ff`);
  expect(
    app.spanStyle("id:notification-sync-chip-uid >> text:UID 已识别").color.toLowerCase(),
  ).toBe(`${DARK.ink.toLowerCase()}ff`);
  await app.setColorScheme("light");
  await app.wait(120);
  await app.waitFor("id:notification-center-cancel-sync >> text:取消本次同步", {
    timeout: 12000,
  });
  expect(app.shows("id:launcher-notifications-badge")).toBe(true);

  // Switch pages: the shell subscription keeps the live badge and panel usable.
  await closeNotificationCenter(app);
  await app.press("id:nav-account");
  await app.waitFor("id:launcher-page-title >> text:账号管理");
  expect(app.shows("id:launcher-notifications-badge")).toBe(true);
  await app.press("id:launcher-notifications-toggle");
  await app.waitFor("id:launcher-notification-center");
  await app.waitFor("id:notification-center-live");
  await app.waitFor("id:notification-center-cancel-sync");

  await app.press("id:notification-center-cancel-sync");
  await app.waitUntil(() => app.texts().some(line => line.includes("已取消本次同步")), {
    timeout: 12000,
  });
  await app.waitFor("id:notification-center-live", { state: "gone" });
  await app.press("id:notification-center-mark-read");
  await app.waitFor("id:launcher-notifications-badge", { state: "gone" });
  await app.press("id:notification-center-clear");
  await app.waitFor("id:notification-center-empty >> text:暂无新通知");

  // Escape closes the panel and returns focus to the bell trigger.
  await app.keyboard.press("escape");
  await app.waitFor("id:launcher-notification-center", { state: "gone" });
  await app.keyboard.press("enter");
  await app.waitFor("id:launcher-notification-center");
  await app.keyboard.press("escape");
  await app.waitFor("id:launcher-notification-center", { state: "gone" });
});

windowsTest("collects launch and capture failures as danger notifications without inline banners", async () => {
  const app = await open(".", { width: 1440, height: 1000 });
  await confirmDirectory(app);
  await app.press("内置抓包模");
  await app.press("模拟内置抓包取消提权");
  await app.press("id:launcher-ordinary-launch");
  expect(app.shows("id:launcher-home >> text:已改为直接启动游戏")).toBe(false);
  await openNotificationCenter(app);
  await app.waitUntil(
    () =>
      app
        .texts()
        .some(line => line.includes("内置抓包监听未启动：已取消内置抓包管理员权限请求")),
    { timeout: 12000 },
  );
  await app.waitUntil(() => app.texts().includes("已请求启动游戏"), {
    timeout: 12000,
  });
  await app.waitFor("id:notification-center-live >> text:上次启动与同步异常", {
    timeout: 12000,
  });
  await app.waitFor("id:launcher-notifications-badge", { timeout: 12000 });
  await closeNotificationCenter(app);
});
