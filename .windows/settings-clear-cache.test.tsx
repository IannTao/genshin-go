// Real Windows window keyboard contract for the Settings image-cache clear
// confirmation. Run with an isolated GENSHIN_GO_DATA_DIR seeded with an
// image-cache index entry and object file so the clear action is enabled.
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

test("clear image cache keeps the ConfirmDialog safety contract and routes the receipt to notifications", async () => {
  const app = await open("../App.tsx", {
    width: 1040,
    height: 900,
    colorScheme: "light",
  });
  await app.press("id:nav-settings");
  await app.press("id:settings-tab-storage");
  await app.scroll("id:launcher-settings-scroll", 800);
  expect(app.enabled("id:image-cache-clear")).toBe(true);

  await app.press("id:image-cache-clear");
  expect(app.shows("id:image-cache-clear-dialog")).toBe(true);
  expect(app.texts()).toContain("确认清理图片缓存？");
  expect(app.texts()).toContain("将执行");
  expect(app.texts()).toContain("会保留");
  expect(app.texts()).toContain("删除本机已缓存的全部图片");
  expect(app.texts()).toContain("游戏记录与成就");

  // Default focus is 取消: Enter safely cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  await app.waitFor("id:image-cache-clear-dialog", { state: "gone" });
  await app.keyboard.press("enter");
  expect(app.shows("id:image-cache-clear-dialog")).toBe(true);

  // Tab moves from 取消 to the confirm action and Enter confirms it.
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:image-cache-clear-dialog", { state: "gone" });
  expect(app.enabled("id:image-cache-clear")).toBe(false);
  expect(app.texts().some(line => line.includes("已用 0.0 MB /"))).toBe(true);

  await openReceipts(app);
  await app.waitUntil(
    () => app.texts().some(line => line.includes("已清理图片缓存")),
    { timeout: 8000 },
  );
  await closeReceipts(app);
});
