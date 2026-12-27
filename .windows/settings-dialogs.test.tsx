// Real Windows window keyboard contracts for the Settings confirmation
// dialogs: default focus on 取消, Enter/Escape cancel, Tab trapping between
// cancel and confirm, and focus returning to the trigger after closing.
import { expect, open, test } from "nsh/test";

type App = Awaited<ReturnType<typeof open>>;

async function openReceipts(app: App) {
  if (!app.shows("id:launcher-notification-center")) {
    await app.press("id:launcher-notifications-toggle");
    await app.waitFor("id:launcher-notification-center");
  }
}

async function closeReceipts(app: App) {
  if (app.shows("id:launcher-notification-center")) {
    await app.wait(500);
    await app.keyboard.press("escape");
    await app.waitFor("id:launcher-notification-center", { state: "gone" });
  }
}

async function waitReceiptMatching(
  app: App,
  predicate: (line: string) => boolean,
  timeout = 8000,
) {
  await openReceipts(app);
  await app.waitUntil(() => app.texts().some(predicate), { timeout });
  await closeReceipts(app);
}

async function verifyCancelContract(
  app: App,
  trigger: string,
  dialog: string,
  title: string,
) {
  await app.press(trigger);
  expect(app.shows(dialog)).toBe(true);
  expect(app.texts()).toContain(title);

  // Default focus is 取消: Enter safely cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  await app.waitFor(dialog, { state: "gone" });

  // Enter reopens from the restored trigger focus.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(true);

  // Two Tabs stay trapped between 取消 and the confirm button, wrapping to 取消.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor(dialog, { state: "gone" });

  // Escape cancels too, and focus returns to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor(dialog, { state: "gone" });

  // Enter reopens from the restored trigger focus, leaving the dialog open.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(true);
}

test("Settings confirmation dialogs keep the keyboard focus contract in a real Windows window", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
  });
  await app.press("id:nav-settings");

  await app.press("id:settings-tab-storage");
  if (!app.enabled("id:encyclopedia-reset")) {
    // Point GENSHIN_GO_ENCYCLOPEDIA_URL at the loopback fixture when running
    // this file without a pre-seeded isolated data directory.
    await app.press("id:encyclopedia-refresh");
    await app.waitUntil(() => app.enabled("id:encyclopedia-reset"), { timeout: 15000 });
  }
  await verifyCancelContract(
    app,
    "id:encyclopedia-reset",
    "id:encyclopedia-reset-dialog",
    "确认重置资料包缓存？",
  );
  await app.keyboard.press("escape");
  await app.waitFor("id:encyclopedia-reset-dialog", { state: "gone" });

  await app.press("id:settings-tab-update");
  await verifyCancelContract(
    app,
    "id:update-channel-beta",
    "id:update-beta-dialog",
    "切换到体验版通道？",
  );
  await app.keyboard.press("escape");
  await app.waitFor("id:update-beta-dialog", { state: "gone" });
  expect(app.spanStyle("id:update-channel-stable >> text:稳定版").fontWeight).toBe(500);

  await verifyCancelContract(
    app,
    "id:settings-reset-update-state",
    "id:update-state-reset-dialog",
    "确认重置更新状态？",
  );

  // Tab moves from 取消 to the confirm action, and Enter confirms it.
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:update-state-reset-dialog", { state: "gone" });
  await waitReceiptMatching(
    app,
    (text) =>
      (text.includes("已重置更新状态") ||
        text.includes("没有可重置的更新状态")) &&
      text.includes("个已下载安装包"),
  );
});