// Real Windows window keyboard contracts for the TSX account page removal and
// history deletion confirmation dialogs.
import { expect, open, test } from "nsh/test";

type TestApp = Awaited<ReturnType<typeof open>>;

async function closeNotificationCenter(app: TestApp) {
  if (app.shows("id:launcher-notification-center")) {
    await app.wait(500);
    await app.keyboard.press("escape");
    await app.waitFor("id:launcher-notification-center", { state: "gone" });
  }
}

async function waitReceipt(app: TestApp, text: string) {
  if (!app.shows("id:launcher-notification-center")) {
    await app.press("id:launcher-notifications-toggle");
    await app.waitFor("id:launcher-notification-center");
  }
  await app.waitUntil(() =>
    app.texts().some((line) => line.includes(text)),
  );
  await closeNotificationCenter(app);
}

async function verifyDialogKeyboardContract(
  app: TestApp,
  dialog: string,
  title: string,
  expectStillPresent: () => void,
  reopen: () => Promise<void>,
) {
  // The default focus is 取消: Enter cancels and leaves the underlying page intact.
  await app.keyboard.press("enter");
  await app.waitFor(dialog, { state: "gone" });
  expectStillPresent();

  // Two Tabs stay trapped between 取消 and the confirm action, wrapping back to cancel.
  await reopen();
  expect(app.shows(dialog)).toBe(true);
  expect(app.texts()).toContain(title);
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor(dialog, { state: "gone" });
  expectStillPresent();

  // Escape cancels the dialog without confirming the destructive action.
  await reopen();
  expect(app.shows(dialog)).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor(dialog, { state: "gone" });
  expectStillPresent();
}

test("TSX account history deletion keeps the keyboard contract in a real Windows window", async () => {
  const app = await open("../App.tsx", { width: 1080, height: 1000 });
  const openHistoryDialog = async () => {
    if (!app.shows("id:account-spaces-panel")) {
      await app.press("id:account-uid-switcher-toggle");
      await app.waitFor("id:account-spaces-panel");
    }
    await app.press("id:account-clear-history-uid-1987654321");
    await app.waitFor("id:profile-history-delete-dialog");
  };

  await app.press("id:nav-account");
  await app.press("id:account-empty-create");
  await app.type("game-uid", "1987654321");
  await app.press("id:account-create-uid");
  await app.waitUntil(() =>
    app.shows("id:account-active-uid >> text:UID 1987654321"),
  );
  await openHistoryDialog();
  expect(app.texts()).toContain("清除记录");
  expect(app.texts()).toContain("删除 UID 1987654321 的历史记录？");

  await verifyDialogKeyboardContract(
    app,
    "id:profile-history-delete-dialog",
    "删除 UID 1987654321 的历史记录？",
    () => {
      expect(app.shows("id:account-active-uid >> text:UID 1987654321")).toBe(true);
      expect(app.texts()).not.toContain("已清除 UID 1987654321 的本机历史记录");
    },
    openHistoryDialog,
  );

  // Tab moves from 取消 to the confirm action; Enter clears the history.
  await openHistoryDialog();
  expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:profile-history-delete-dialog"));
  await waitReceipt(app, "已清除 UID 1987654321 的本机历史记录");
});

test("TSX account removal keeps the keyboard contract in a real Windows window", async () => {
  const app = await open("../App.tsx", { width: 1080, height: 1000 });
  const openRemovalDialog = async () => {
    await app.press("id:account-remove-account");
    await app.waitFor("id:account-removal-dialog");
  };

  await app.press("id:nav-account");
  await app.press("模拟扫码确认");
  await app.press("id:account-empty-scan");
  await app.waitUntil(
    () => app.shows("id:account-authorization-card >> text:米哈游账号：10001"),
    { timeout: 12000 },
  );
  await app.press("id:account-manage-toggle");
  await app.waitFor("id:account-remove-account");

  // Reading order after 更多管理: 检查授权 -> 移除账号 -> removal dialog.
  await openRemovalDialog();
  expect(app.texts()).toContain("移除米哈游账号 10001？");

  await verifyDialogKeyboardContract(
    app,
    "id:account-removal-dialog",
    "移除米哈游账号 10001？",
    () => {
      expect(app.shows("id:account-authorization-card >> text:米哈游账号：10001")).toBe(true);
    },
    openRemovalDialog,
  );

  // Tab moves from 取消 to the confirm action; Enter removes the account.
  await openRemovalDialog();
  expect(app.shows("id:account-removal-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  // Removing an account keeps its UID data spaces and cached role data, so
  // the authorization card returns to the unbound state instead of the empty overview.
  await app.waitFor("尚未保存米哈游账号");
  expect(app.shows("id:account-removal-dialog")).toBe(false);
  await waitReceipt(app, "已移除米游社授权，游戏记录已保留。");
});

test("TSX account UID space removal keeps the keyboard contract in a real Windows window", async () => {
  const app = await open("../App.tsx", { width: 1080, height: 1000 });
  const openRemovalDialog = async () => {
    if (!app.shows("id:account-spaces-panel")) {
      await app.press("id:account-uid-switcher-toggle");
      await app.waitFor("id:account-spaces-panel");
    }
    await app.press("id:account-remove-uid-1987654322");
    await app.waitFor("id:account-uid-space-delete-dialog");
  };

  await app.press("id:nav-account");
  await app.press("id:account-empty-create");
  await app.type("game-uid", "1987654322");
  await app.press("id:account-create-uid");
  await app.waitUntil(() =>
    app.shows("id:account-active-uid >> text:UID 1987654322"),
  );
  await openRemovalDialog();
  expect(app.texts()).toContain("移除 UID 1987654322 的数据空间？");

  await verifyDialogKeyboardContract(
    app,
    "id:account-uid-space-delete-dialog",
    "移除 UID 1987654322 的数据空间？",
    () => {
      expect(app.shows("id:account-active-uid >> text:UID 1987654322")).toBe(true);
      expect(app.texts()).not.toContain("已移除 UID 1987654322 的数据空间");
    },
    openRemovalDialog,
  );

  // Tab moves from 取消 to the confirm action; Enter removes the UID space.
  await openRemovalDialog();
  expect(app.shows("id:account-uid-space-delete-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:account-uid-space-delete-dialog"));
  await waitReceipt(app, "已移除 UID 1987654322 的数据空间");
  expect(app.shows("id:account-active-uid >> text:UID 1987654322")).toBe(false);
});
