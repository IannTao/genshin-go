// Real Windows window keyboard contract for the ConfirmDialog-backed UIGF
// ownership dialog: Cancel stays the default focus, Tab/Shift+Tab cycle the
// interactive record-group and target-UID children in both directions, Enter
// activates focused child controls, Escape/Enter cancel safely, closing
// restores the trigger, and the confirm action presents the primary variant.
import { expect, open, test } from "nsh/test";
import { LIGHT } from "../ui/design/tokens";

type App = Awaited<ReturnType<typeof open>>;

const TARGET_UID = "1987654321";
const SOURCE_FILE = "tests/data/uigf-v4.1-unknown-uid.json";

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

async function submitImportFile(app: App, uid: string) {
  await app.press("id:nav-wishes");
  await app.waitUntil(() =>
    app.texts().some((text) => text.startsWith(`UID ${uid}`)),
  );
  if (app.shows("id:wish-import-empty-open")) {
    await app.press("id:wish-import-empty-open");
  } else {
    await app.press("id:wish-import-open");
  }
  await app.waitFor("id:wish-import-panel");
  expect(app.shows("id:uigf-file-label >> text:UIGF 文件路径")).toBe(true);
  expect(app.shows("id:uigf-file-field >> label:UIGF 文件路径")).toBe(true);
  await app.clear("uigf-file");
  await app.type("uigf-file", SOURCE_FILE);
  await app.press("id:wish-import-start");
  await app.waitFor("id:wish-import-dialog");
}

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

test(
  "UIGF ownership ConfirmDialog cycles interactive children in both Tab directions",
  async () => {
    const app = await open("../App.tsx", {
      width: 1040,
      height: 900,
      colorScheme: "light",
    });
    await ensureUidSpace(app, TARGET_UID);
    await submitImportFile(app, TARGET_UID);

    expect(app.texts()).toContain("确认导入 UIGF 祈愿记录");
    expect(app.texts()).toContain("已选记录组 1（UID 无法识别 · 2 条）");
    expect(app.texts()).toContain("导入至 UID 1987654321");
    expect(app.texts()).toContain("请选择目标 UID 后再导入");

    // Default focus is 取消: Enter safely cancels, returns focus to the start
    // trigger, and Enter reopens from that restored trigger focus.
    await app.keyboard.press("enter");
    await app.waitFor("id:wish-import-dialog", { state: "gone" });
    await app.keyboard.press("enter");
    expect(app.shows("id:wish-import-dialog")).toBe(true);

    // Shift+Tab is the reverse direction: from 取消 it wraps past the disabled
    // confirm button to the target-UID control (skipping the selected group),
    // then back to the selected record-group control.
    await app.keyboard.press("shift+tab");
    await app.keyboard.press("enter");
    await app.waitUntil(() =>
      app.shows(`id:wish-import-target-${TARGET_UID} >> text:已选目标 UID ${TARGET_UID}`),
    );
    expect(app.texts()).toContain("新增");
    expect(app.texts()).toContain("重复");
    expect(app.texts()).toContain("冲突");
    await app.keyboard.press("shift+tab");
    await app.keyboard.press("enter");
    await app.waitUntil(() =>
      app.shows(`id:wish-import-target-${TARGET_UID} >> text:导入至 UID ${TARGET_UID}`),
    );
    await app.keyboard.press("shift+tab");
    await app.keyboard.press("escape");
    await app.waitFor("id:wish-import-dialog", { state: "gone" });
    await app.keyboard.press("enter");
    expect(app.shows("id:wish-import-dialog")).toBe(true);

    // Forward from 取消: selected record group stays an interactive control,
    // then the target-UID button, then the now-enabled primary confirm button,
    // wrapping back to 取消 where Enter cancels safely.
    await app.keyboard.press("tab");
    await app.keyboard.press("tab");
    await app.keyboard.press("enter");
    await app.waitUntil(() =>
      app.shows(`id:wish-import-target-${TARGET_UID} >> text:已选目标 UID ${TARGET_UID}`),
    );
    await app.keyboard.press("tab");
    const confirmBackground = app
      .viewStyle("id:wish-import-dialog-confirm")
      ?.backgroundColor?.toLowerCase();
    expect(confirmBackground).toBe(`${LIGHT.primaryBg}ff`);
    expect(confirmBackground).not.toBe(`${LIGHT.dangerSolidBg}ff`);
    await app.keyboard.press("tab");
    await app.keyboard.press("enter");
    await app.waitFor("id:wish-import-dialog", { state: "gone" });
    await app.keyboard.press("enter");
    expect(app.shows("id:wish-import-dialog")).toBe(true);

    // Keyboard-only import: select target, Tab to 备份并导入, Enter confirms.
    await app.keyboard.press("tab");
    await app.keyboard.press("tab");
    await app.keyboard.press("enter");
    await app.waitUntil(() =>
      app.shows(`id:wish-import-target-${TARGET_UID} >> text:已选目标 UID ${TARGET_UID}`),
    );
    await app.keyboard.press("tab");
    await app.keyboard.press("enter");
    await app.waitFor("id:wish-import-dialog", { state: "gone" });
    await openReceipts(app);
    await app.waitUntil(
      () =>
        app.texts().some((text) =>
          text.startsWith(`已导入 UID ${TARGET_UID} 的祈愿记录：新增 2，重复 0，冲突 0`),
        ),
      { timeout: 15000 },
    );
    expect(
      app.texts().includes("已取消 UIGF 导入，本机祈愿记录未变更"),
    ).toBe(true);
    await closeReceipts(app);
    expect(app.texts()).toContain("祈愿统计 · 共 2 抽");
  },
  60000,
);
