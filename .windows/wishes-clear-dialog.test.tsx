// Real Windows window keyboard contract for the destructive wish-clear
// ConfirmDialog opened from the wishes page "更多" menu: Cancel keeps the
// default focus, Tab stays trapped inside the modal, Escape closes and returns
// focus to the menu trigger, the confirm action uses the danger variant, and
// clearing writes a backup before emptying the UID's wish records.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../ui/design/tokens";

type App = Awaited<ReturnType<typeof open>>;
const UID = "1987654329";
const SOURCE_FILE = "tests/data/uigf-v4.1-multi.json";

async function ensureUidSpace(app: App, uid: string) {
  await app.press("id:nav-account");
  if (!app.shows("id:game-uid")) {
    if (app.shows("id:account-overview-empty")) {
      await app.press("id:account-empty-create");
    } else if (!app.shows("id:account-spaces-panel")) {
      await app.press("id:account-uid-switcher-toggle");
      await app.waitFor("id:account-spaces-panel");
    }
  }
  if (app.shows(`id:account-switch-uid-${uid}`)) {
    await app.press(`id:account-switch-uid-${uid}`);
  } else {
    await app.clear("game-uid");
    await app.type("game-uid", uid);
    await app.press("id:account-create-uid");
  }
  await app.waitUntil(() =>
    app.shows(`id:account-active-uid >> text:UID ${uid}`),
  );
}

async function importWishes(app: App) {
  await app.press("id:nav-wishes");
  await app.waitUntil(() =>
    app.texts().some((text) => text.startsWith(`UID ${UID}`)),
  );
  await app.press("id:wish-import-empty-open");
  await app.waitFor("id:wish-import-panel");
  await app.clear("uigf-file");
  await app.type("uigf-file", SOURCE_FILE);
  await app.press("id:wish-import-start");
  await app.waitFor("id:wish-import-dialog");
  if (app.shows("id:wish-import-group-1")) {
    await app.press("id:wish-import-group-1");
  }
  if (app.shows(`id:wish-import-target-${UID} >> text:导入至 UID ${UID}`)) {
    await app.press(`id:wish-import-target-${UID}`);
    await app.waitUntil(() =>
      app.shows(`id:wish-import-target-${UID} >> text:已选目标 UID ${UID}`),
    );
  }
  await app.press("id:wish-import-dialog-confirm");
  await app.waitFor("id:wish-import-dialog", { state: "gone" });
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes(`UID ${UID}`)),
  );
}

async function openClearDialog(app: App) {
  await app.press("id:wish-more-open");
  await app.waitFor("id:wish-more-menu");
  await app.press("id:wish-more-clear");
  await app.waitFor("id:wish-clear-dialog");
}

async function waitReceipt(app: App, text: string, timeout = 8000) {
  if (!app.shows("id:launcher-notification-center")) {
    await app.press("id:launcher-notifications-toggle");
    await app.waitFor("id:launcher-notification-center");
  }
  await app.waitUntil(
    () => app.texts().some((line) => line.includes(text)),
    { timeout },
  );
  await app.wait(500);
  await app.keyboard.press("escape");
  await app.waitFor("id:launcher-notification-center", { state: "gone" });
}

test(
  "wish clear ConfirmDialog defaults to cancel, traps focus, restores trigger focus and clears after backup",
  async () => {
    const app = await open("../App.tsx", {
      width: 1200,
      height: 900,
      colorScheme: "light",
    });
    await ensureUidSpace(app, UID);
    await importWishes(app);
    expect(app.texts()).toContain("祈愿统计 · 共 2 抽");

    await openClearDialog(app);
    expect(app.texts()).toContain(`清空 UID ${UID} 的祈愿记录？`);
    expect(app.shows("id:wish-clear-dialog-danger-icon")).toBe(true);
    expect(app.shows("id:wish-clear-card")).toBe(true);
    const confirmBg = app
      .viewStyle("id:wish-clear-dialog-confirm")
      ?.backgroundColor?.toLowerCase();
    expect(confirmBg).toBe(`${LIGHT.dangerSolidBg}ff`);
    expect(confirmBg).not.toBe(`${LIGHT.primaryBg}ff`);

    // Default focus is 取消: Enter cancels and returns focus to 更多 trigger.
    await app.keyboard.press("enter");
    await app.waitFor("id:wish-clear-dialog", { state: "gone" });
    expect(app.texts()).toContain("祈愿统计 · 共 2 抽");

    // Enter on the restored more trigger reopens the menu, proving focus
    // returned to the trigger after the dialog closed.
    await app.keyboard.press("enter");
    await app.waitFor("id:wish-more-menu");
    await app.keyboard.press("escape");
    await app.waitFor("id:wish-more-menu", { state: "gone" });

    await openClearDialog(app);
    // Two Tabs stay trapped on Cancel / Confirm and wrap back to Cancel.
    await app.keyboard.press("tab");
    expect(app.accessibility("id:wish-clear-dialog-confirm")).toBeDefined();
    await app.keyboard.press("tab");
    await app.keyboard.press("enter");
    await app.waitFor("id:wish-clear-dialog", { state: "gone" });
    expect(app.texts()).toContain("祈愿统计 · 共 2 抽");

    // Escape closes safely and returns focus to the more trigger.
    await openClearDialog(app);
    await app.keyboard.press("escape");
    await app.waitFor("id:wish-clear-dialog", { state: "gone" });
    expect(app.texts()).toContain("祈愿统计 · 共 2 抽");

    // Tab from Cancel to Confirm and Enter performs the backed-up clear.
    await app.keyboard.press("enter");
    await app.waitFor("id:wish-more-menu");
    await app.press("id:wish-more-clear");
    await app.waitFor("id:wish-clear-dialog");
    await app.keyboard.press("tab");
    await app.keyboard.press("enter");
    await app.waitFor("id:wish-clear-dialog", { state: "gone" });
    await app.waitUntil(() => app.shows("id:wishes-empty-state"));
    expect(app.texts()).toContain(`UID ${UID} 暂无祈愿记录`);
    await waitReceipt(app, `已清空 UID ${UID} 的祈愿记录（2 条）。清空前备份：`);
    expect(app.texts().join("\n")).not.toContain("祈愿统计 · 共 2 抽");
  },
  60000,
);
