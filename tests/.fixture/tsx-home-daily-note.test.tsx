// Headless TSX contracts for issue 310 Home real-time daily note: 60:40 main
// row, four business states, permanent lixing row, cached icons, detail
// ContentDialog and notification-center refresh receipts.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../../ui/design/tokens";
import {
  closeNotificationCenter,
  openNotificationCenter,
  openHomePage,
  waitForText,
} from "./ui-test-helpers";

type TestApp = Awaited<ReturnType<typeof open>>;

async function authorizeAccount(app: TestApp) {
  await app.press("id:nav-account");
  await app.waitFor("id:account-empty-scan", { timeout: 8000 });
  await app.press("模拟扫码确认");
  await app.press("id:account-empty-scan");
  await app.waitFor("id:account-scan-dialog");
  await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
  await app.waitFor("id:account-authorization-card >> text:米哈游账号：10001", {
    timeout: 12000,
  });
  await openHomePage(app);
}

async function waitNormalNote(app: TestApp) {
  await app.waitFor("id:home-note-badge");
  await app.waitUntil(
    () => app.texts().some((line) => line.startsWith("同步于 ")),
    { timeout: 12000 },
  );
  await app.waitFor("id:home-note-resin >> text:18");
  await app.waitFor("id:home-note-lixing-period >> text:8/8");
  await app.waitFor("id:home-note-lixing-week >> text:5/5");
}

async function openDailyControls(app: TestApp) {
  if (!app.shows("id:fixture-daily-note-alert")) {
    await app.press("id:fixture-daily-note-controls");
    await app.waitFor("id:fixture-daily-note-alert");
  }
}

function countAlerts(node: {
  role?: string | null;
  children?: unknown[];
} | null): number {
  if (!node) return 0;
  const children = Array.isArray(node.children) ? node.children : [];
  return (
    (node.role === "alert" ? 1 : 0) +
    children.reduce(
      (total, child) =>
        total +
        countAlerts(child as { role?: string | null; children?: unknown[] }),
      0,
    )
  );
}

test("renders the 60:40 main row, permanent lixing row, cached icons and detail dialog", async () => {
  const app = await open(".", { width: 1920, height: 1280, colorScheme: "light" });
  await app.waitFor("id:home-daily-note-card");
  expect(app.shows("id:home-note-unbound >> text:尚未绑定米哈游账号")).toBe(true);
  expect(app.shows("id:home-note-bind >> text:前往扫码绑定")).toBe(true);
  expect(app.shows("id:home-daily-note-card >> text:添加小组件")).toBe(false);
  expect(app.shows("id:home-note-refresh")).toBe(false);
  expect(app.shows("id:home-note-more")).toBe(false);

  await authorizeAccount(app);
  await waitNormalNote(app);

  // Normal state values and the permanent lixing dual progress row.
  expect(app.shows("id:home-note-header >> text:实时便签")).toBe(true);
  expect(app.shows("id:home-note-expedition >> text:5/5")).toBe(true);
  expect(app.shows("id:home-note-home-coin >> text:780/2400")).toBe(true);
  expect(app.shows("id:home-note-commission >> text:已全部领取")).toBe(true);
  expect(app.shows("id:home-note-lixing >> text:砺行修远")).toBe(true);
  expect(app.shows("id:home-note-lixing-period >> text:本期进度")).toBe(true);
  expect(app.shows("id:home-note-lixing-week >> text:本周进度")).toBe(true);
  expect(app.shows("id:home-note-resin >> text:/200")).toBe(true);
  expect(app.shows("id:home-note-resin-eta")).toBe(true);
  expect(app.shows("id:home-note-resin-eta-short")).toBe(true);
  expect(app.accessibility("id:home-note-resin-progress")?.role).toBe("progressbar");
  expect(app.shows("id:home-note-resin-progress-fill")).toBe(true);

  // All five metric rows load official cached icons instead of placeholders.
  await app.waitFor("id:home-note-icon-resin-image");
  await app.waitFor("id:home-note-icon-expedition-image");
  await app.waitFor("id:home-note-icon-home_coin-image");
  await app.waitFor("id:home-note-icon-commission-image");
  await app.waitFor("id:home-note-icon-lixing-image");
  expect(app.shows("id:home-note-icon-resin-fallback")).toBe(false);
  expect(app.shows("id:home-note-icon-lixing-fallback")).toBe(false);

  // Flat surfaces with no shadows.
  expect(app.viewStyle("id:home-daily-note-card")?.boxShadow).toBeFalsy();
  expect(app.viewStyle("id:home-note-resin")?.boxShadow).toBeFalsy();

  // Detail dialog: boss discount, transformer cooldown and five expeditions.
  await app.waitFor("id:home-note-more");
  await app.press("id:home-note-more");
  await app.waitFor("id:home-note-detail-dialog", { timeout: 8000 });
  expect(app.accessibility("id:home-note-detail-dialog")?.role).toBe("dialog");
  expect(app.shows("id:home-note-detail-dialog >> text:实时便签详情")).toBe(true);
  expect(app.shows("id:home-note-detail-boss >> text:3/3")).toBe(true);
  expect(app.shows("id:home-note-detail-boss >> text:本周剩余 3 次消耗减半")).toBe(true);
  expect(app.shows("id:home-note-detail-transformer >> text:冷却中")).toBe(true);
  expect(app.shows("id:home-note-detail-transformer >> text:剩余 4 天 6 小时")).toBe(true);
  expect(app.shows("id:home-note-detail-expedition-summary >> text:5/5")).toBe(true);
  expect(app.viewStyle("id:home-note-detail-card")?.boxShadow).toBeFalsy();
  const names = ["班尼特", "菲谢尔", "申鹤", "夜兰", "久岐忍"];
  for (let index = 0; index < 5; index += 1) {
    const row = `id:home-note-detail-expedition-${index}`;
    expect(app.shows(row)).toBe(true);
    expect(app.shows(`${row} >> text:${names[index]}`)).toBe(true);
    expect(app.shows(`${row} >> text:进行中`)).toBe(true);
    expect(app.shows(`id:home-note-detail-avatar-${index}-image`)).toBe(true);
  }
  expect(app.shows("id:home-note-detail-expedition-0 >> text:12 小时 18 分")).toBe(true);
  expect(app.shows("id:home-note-detail-expedition-2 >> text:14 小时 5 分")).toBe(true);
  expect(app.shows("id:home-note-detail-expedition-4 >> text:16 小时 40 分")).toBe(true);

  // Esc closes and restores trigger focus: Enter reopens the dialog.
  await app.keyboard.press("escape");
  await app.waitFor("id:home-note-detail-dialog", { state: "gone" });
  await app.keyboard.press("enter");
  await app.waitFor("id:home-note-detail-dialog");
  await app.press("id:home-note-detail-close");
  await app.waitFor("id:home-note-detail-dialog", { state: "gone" });
});

test("covers high-saturation, syncing, missing lixing, degraded cache and receipts", async () => {
  const app = await open(".", { width: 1920, height: 1280, colorScheme: "light" });
  await app.waitFor("id:home-daily-note-card");
  // The unbound CTA routes to account management.
  await app.press("id:home-note-bind");
  await app.waitFor("id:launcher-page-title >> text:账号管理");
  await openHomePage(app);
  await authorizeAccount(app);
  await waitNormalNote(app);
  await openDailyControls(app);

  // Alert state: resin overflow, full realm currency, unclaimed commission and
  // three completed expeditions switch to semantic warning surfaces.
  await app.press("id:fixture-daily-note-alert");
  await app.press("id:home-note-refresh");
  await app.waitFor("id:home-note-badge >> text:树脂即将满溢", { timeout: 12000 });
  expect(app.shows("id:home-note-resin >> text:194")).toBe(true);
  expect(app.shows("id:home-note-expedition >> text:5/5 · 可领取")).toBe(true);
  expect(app.shows("id:home-note-home-coin >> text:2400/2400 · 已满")).toBe(true);
  expect(app.shows("id:home-note-commission >> text:已完成 3/4 · 未领")).toBe(true);
  expect(app.shows("id:home-note-lixing-period >> text:6/8")).toBe(true);
  expect(app.shows("id:home-note-lixing-week >> text:3/5")).toBe(true);
  expect(app.viewStyle("id:home-note-resin")?.backgroundColor?.toLowerCase()).toBe(
    `${LIGHT.warningBg.toLowerCase()}ff`,
  );
  await openNotificationCenter(app);
  await app.waitFor("id:notification-daily-note");
  await waitForText(app, "实时便签已刷新");
  await closeNotificationCenter(app);

  // Syncing state disables refresh and labels the badge while in flight.
  await app.press("id:fixture-daily-note-slow");
  await app.press("id:home-note-refresh");
  await app.waitFor("id:home-note-badge >> text:同步中…", { timeout: 5000 });
  expect(app.enabled("id:home-note-refresh")).toBe(false);
  await app.waitFor("id:home-note-badge >> text:树脂即将满溢", { timeout: 8000 });
  await app.press("id:fixture-daily-note-fast");

  // Missing lixing fields stay permanently rendered as neutral placeholders.
  await app.press("id:fixture-daily-note-lixing-missing");
  await app.press("id:home-note-refresh");
  await app.waitFor("id:home-note-lixing-period >> text:—", { timeout: 12000 });
  expect(app.shows("id:home-note-lixing-week >> text:—")).toBe(true);
  expect(app.shows("id:home-note-lixing")).toBe(true);
  expect(app.shows("id:home-note-lixing >> text:本期进度")).toBe(true);
  expect(app.shows("id:home-note-lixing >> text:本周进度")).toBe(true);
  expect(app.shows("id:home-note-lixing >> text:0/0")).toBe(false);
  expect(app.shows("id:home-note-resin >> text:18")).toBe(true);

  // Restore normal, then reopen the app with a retained local cache and an
  // authorization failure to prove startup restores cache data immediately.
  await app.press("id:fixture-daily-note-normal");
  await app.press("id:home-note-refresh");
  await app.waitFor("id:home-note-lixing-period >> text:8/8", { timeout: 12000 });
  await app.press("id:fixture-daily-note-auth");
  await app.press("重新打开启动器");
  await app.waitFor("id:home-daily-note-card");
  await app.waitFor("id:home-note-degraded", { timeout: 12000 });
  expect(app.texts().some((line) => /缓存 · \d{2}:\d{2}/.test(line))).toBe(true);
  expect(app.shows("id:home-note-resin >> text:18")).toBe(true);
  expect(app.texts()).toContain("余 24 小时 16 分");
  expect(app.shows("id:home-note-lixing-period >> text:8/8")).toBe(true);
  expect(app.shows("id:home-note-retry >> text:重试刷新")).toBe(true);
  expect(app.shows("id:home-note-renew >> text:前往续期")).toBe(true);
  expect(
    app.texts().some((line) => line.includes("当前显示") && line.includes("缓存快照")),
  ).toBe(true);
  expect(countAlerts(app.accessibility("id:home-daily-note-card"))).toBeLessThanOrEqual(1);

  // Manual retry keeps the degraded cached view and records the failure receipt.
  await app.press("id:home-note-retry");
  await app.waitFor("id:home-note-degraded", { timeout: 12000 });
  await openNotificationCenter(app);
  await app.waitFor("id:notification-daily-note");
  await waitForText(app, "实时便签授权已失效");
  await closeNotificationCenter(app);

  // Renewal route opens account management.
  await app.press("id:home-note-renew");
  await app.waitFor("id:launcher-page-title >> text:账号管理");
  await openHomePage(app);

  // Risk-control verification keeps the timestamped cache, explains the
  // account risk-control path and offers re-binding instead of only a code.
  await openDailyControls(app);
  await app.press("id:fixture-daily-note-risk");
  await app.press("id:home-note-retry");
  await app.waitFor("id:home-note-degraded", { timeout: 12000 });
  await waitForText(app, "米游社账号触发风控或需要安全验证");
  await waitForText(app, "米游社 App");
  await waitForText(app, "重新绑定设备");
  expect(app.texts().some((line) => /缓存 · \d{2}:\d{2}/.test(line))).toBe(true);
  expect(app.shows("id:home-note-renew >> text:重新绑定")).toBe(true);
  expect(app.shows("id:home-note-retry >> text:重试刷新")).toBe(true);
  await openNotificationCenter(app);
  await app.waitFor("id:notification-daily-note");
  await waitForText(app, "实时便签账号被风控");
  await waitForText(app, "已保留");
  await closeNotificationCenter(app);
  expect(countAlerts(app.accessibility("id:home-daily-note-card"))).toBeLessThanOrEqual(1);
  expect(app.shows("id:home-note-home-coin >> text:780/2400")).toBe(true);
  expect(app.shows("id:home-note-resin >> text:18")).toBe(true);
  expect(app.shows("id:home-note-lixing-period >> text:8/8")).toBe(true);

  // Risk success returns to the normal state and updates the cache.
  await openDailyControls(app);
  await app.press("id:fixture-daily-note-normal");
  await app.press("id:home-note-retry");
  await app.waitUntil(
    () =>
      !app.shows("id:home-note-degraded") &&
      app.texts().some((line) => line.startsWith("同步于 ")),
    { timeout: 12000 },
  );
  await app.waitFor("id:home-note-lixing-period >> text:8/8");
});
