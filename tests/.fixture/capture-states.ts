// Deterministic UI state matrix flows shared by capture-ui.ps1.
// Root flows drive the isolated seeded production entry; fixture flows drive
// the isolated tests/.fixture host (daily-note risk, verify issues, live sync).
import type { App } from "nsh/test";
import { confirmDirectory } from "./ui-test-helpers";

export const CAPTURE_FIXED_TIME = new Date(2026, 11, 29, 12, 34, 56).getTime();

async function waitForText(app: App, text: string, timeout = 15000) {
  await app.waitUntil(
    () => app.texts().some((line) => line.includes(text)),
    { timeout },
  );
}

async function waitForSelected(app: App, selector: string, timeout = 15000) {
  await app.waitUntil(
    () => app.accessibility(selector)?.selected === true,
    { timeout },
  );
}

async function capturePair(app: App, dir: string, base: string) {
  await app.setColorScheme("light");
  await app.wait(140);
  await app.screenshot(`${dir}/${base}-light.png`);
  await app.setColorScheme("dark");
  await app.wait(140);
  await app.screenshot(`${dir}/${base}-dark.png`);
  await app.setColorScheme("light");
  await app.wait(140);
}

async function waitForAchievementsReady(app: App) {
  await app.waitFor("id:achievement-toolbar", { timeout: 15000 });
  await app.waitFor("id:achievement-collection-0-icon-image", { timeout: 15000 });
  await app.waitFor("id:achievement-collection-74-icon-image", { timeout: 15000 });
  await app.waitFor("id:achievement-kpi-earned-value-icon-image", { timeout: 15000 });
  await app.waitFor("id:achievement-row-reward-icon-80001-image", { timeout: 15000 });
  for (let collectionId = 0; collectionId < 160; collectionId += 1) {
    if (app.shows(`id:achievement-collection-${collectionId}-icon-placeholder`)) {
      await app.waitFor(`id:achievement-collection-${collectionId}-icon-image`, {
        timeout: 15000,
      });
    }
  }
}

async function waitForNormalDailyNote(app: App) {
  await app.waitFor("id:home-note-badge", { timeout: 15000 });
  await app.waitUntil(
    () => app.texts().some((line) => line.startsWith("同步于 ")),
    { timeout: 15000 },
  );
  await app.waitFor("id:home-note-resin >> text:18", { timeout: 15000 });
  await app.waitFor("id:home-note-lixing-period >> text:8/8", { timeout: 15000 });
  await app.waitFor("id:home-note-lixing-week >> text:5/5", { timeout: 15000 });
}

async function openFixtureDailyControls(app: App) {
  if (!app.shows("id:fixture-daily-note-alert")) {
    await app.press("id:fixture-daily-note-controls");
    await app.waitFor("id:fixture-daily-note-alert");
  }
}

async function hideFixtureControls(app: App) {
  if (app.shows("id:capture-fixture-hide")) {
    await app.press("id:capture-fixture-hide");
  }
  await app.wait(160);
}

export async function runRootState(
  app: App,
  state: string,
  dir: string,
  base: string,
) {
  switch (state) {
    case "achievements-filter-active": {
      await app.press("id:nav-achievements");
      await waitForAchievementsReady(app);
      await app.press("id:achievement-commission-filter");
      await waitForSelected(app, "id:achievement-commission-filter");
      await app.waitFor("id:achievement-reset-filters");
      await app.wait(200);
      break;
    }
    case "achievements-empty": {
      await app.press("id:nav-achievements");
      await waitForAchievementsReady(app);
      await app.type("achievement-search", "不存在的成就zzz");
      await app.waitFor("id:achievement-empty-results", { timeout: 12000 });
      await app.waitFor("id:achievement-reset-filters");
      await app.wait(200);
      break;
    }
    case "inventory-materials": {
      await app.press("id:nav-inventory");
      await app.waitFor("id:inventory-toolbar", { timeout: 15000 });
      await app.press("id:inventory-category-materials");
      await app.waitFor("id:inventory-material-card-0", { timeout: 15000 });
      await app.press("id:inventory-order");
      await app.waitFor("id:inventory-sort-quantity", { timeout: 8000 });
      await app.press("id:inventory-sort-quantity");
      await app.waitFor("id:inventory-order >> text:按数量", { timeout: 8000 });
      await app.waitFor("id:inventory-material-card-0", { timeout: 15000 });
      await app.wait(220);
      break;
    }
    case "inventory-filter-active": {
      await app.press("id:nav-inventory");
      await app.waitFor("id:inventory-toolbar", { timeout: 15000 });
      await app.press("id:inventory-category-weapons");
      await app.waitFor("id:inventory-filter-weapon-type-claymore", { timeout: 12000 });
      await app.press("id:inventory-filter-weapon-type-claymore");
      await waitForSelected(app, "id:inventory-filter-weapon-type-claymore");
      await app.press("id:inventory-filter-locked-locked");
      await waitForSelected(app, "id:inventory-filter-locked-locked");
      await app.waitFor("id:inventory-filter-reset");
      await app.wait(220);
      break;
    }
    case "game-session-filter-week":
    case "game-session-filter-cross": {
      await app.press("id:nav-game");
      await app.waitFor("id:playtime-sessions-table", { timeout: 15000 });
      const selector =
        state === "game-session-filter-week"
          ? "id:playtime-session-filter-week"
          : "id:playtime-session-filter-cross";
      await app.press(selector);
      await waitForSelected(app, selector);
      await app.wait(220);
      break;
    }
    case "account-create-form": {
      await app.press("id:nav-account");
      await app.waitFor("id:account-uid-switcher-toggle", { timeout: 15000 });
      await app.press("id:account-uid-switcher-toggle");
      await app.waitFor("id:account-spaces-panel", { timeout: 12000 });
      await app.waitFor("id:game-uid", { timeout: 12000 });
      await app.type("game-uid", "12345678");
      await app.waitFor("id:game-uid-error", { timeout: 12000 });
      await app.wait(180);
      break;
    }
    case "home-narrow": {
      await app.waitFor("id:home-launch-bar", { timeout: 15000 });
      await app.waitFor("id:home-daily-note-card", { timeout: 15000 });
      await app.waitFor("id:home-note-icon-resin-image", { timeout: 15000 });
      await app.waitFor("id:home-playtime-card", { timeout: 15000 });
      await app.wait(220);
      break;
    }
    default:
      throw new Error(`unknown root capture state: ${state}`);
  }
  await capturePair(app, dir, base);
}

export async function runFixtureState(
  app: App,
  state: string,
  dir: string,
  base: string,
) {
  switch (state) {
    case "home-risk-degraded": {
      await app.waitFor("id:home-daily-note-card", { timeout: 15000 });
      await confirmDirectory(app);
      await app.press("id:nav-account");
      await app.waitFor("id:account-empty-scan", { timeout: 8000 });
      await app.press("模拟扫码确认");
      await app.press("id:account-empty-scan");
      await app.waitFor("id:account-scan-dialog");
      await app.waitFor("id:account-scan-dialog", { state: "gone", timeout: 12000 });
      await app.waitFor("id:account-authorization-card >> text:米哈游账号：10001", {
        timeout: 12000,
      });
      await app.press("id:nav-home");
      await app.waitFor("id:launcher-home", { timeout: 12000 });
      await waitForNormalDailyNote(app);
      await openFixtureDailyControls(app);
      await app.press("id:fixture-daily-note-risk");
      await app.press("id:home-note-refresh");
      await app.waitFor("id:home-note-degraded", { timeout: 12000 });
      await waitForText(app, "米游社账号触发风控或需要安全验证");
      await waitForText(app, "米游社 App");
      await waitForText(app, "重新绑定设备");
      await app.waitFor("id:home-note-renew >> text:重新绑定", { timeout: 8000 });
      await app.waitFor("id:home-note-retry >> text:重试刷新", { timeout: 8000 });
      await hideFixtureControls(app);
      break;
    }
    case "game-verify-filter-active": {
      await app.press("模拟仅发现一处安装");
      await app.press("重新打开启动器");
      await app.press("确认保存目录");
      await app.press("重新打开启动器");
      await app.press("游戏管理");
      await app.waitFor("id:game-verify-task-card", { timeout: 15000 });
      await app.press("模拟校验三类问题");
      await app.press("开始校验");
      await app.waitFor("id:game-verify-issues-table", { timeout: 15000 });
      await app.waitFor("id:game-verify-issue-filter-size >> text:大小不符 (1)", {
        timeout: 12000,
      });
      await app.press("id:game-verify-issue-filter-size");
      await waitForSelected(app, "id:game-verify-issue-filter-size");
      await hideFixtureControls(app);
      break;
    }
    case "home-notification-sync": {
      await confirmDirectory(app);
      await app.press("内置抓包模");
      await app.press("模拟内置抓包在角色前暂停");
      await hideFixtureControls(app);
      await app.press("id:launcher-ordinary-launch");
      await app.waitFor("id:home-launch-toast", { timeout: 12000 });
      await app.waitFor("id:launcher-notifications-badge", { timeout: 12000 });
      await app.press("id:home-launch-toast-open");
      await app.waitFor("id:launcher-notification-center", { timeout: 12000 });
      await app.wait(320);
      await app.waitFor("id:notification-center-live", { timeout: 12000 });
      await app.waitUntil(
        () =>
          app.shows(
            "id:notification-center-live >> text:游戏已启动 · 内置抓包同步中",
          ),
        { timeout: 12000 },
      );
      await app.waitFor("id:notification-sync-chip-uid >> text:UID 已识别", {
        timeout: 12000,
      });
      await app.waitFor("id:notification-sync-chip-roster", { timeout: 12000 });
      await app.waitFor("id:notification-sync-chip-inventory", { timeout: 12000 });
      await app.waitFor("id:notification-sync-chip-achievements", { timeout: 12000 });
      await app.wait(220);
      break;
    }
    default:
      throw new Error(`unknown fixture capture state: ${state}`);
  }
  await capturePair(app, dir, base);
}
