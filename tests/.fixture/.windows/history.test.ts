import { expect, open, test } from "nsh/test";

test("Windows keyboard reaches history deletion in reading order, traps Tab, cancels on Enter/Esc, and restores focus", async () => {
  const app = await open("../nsh.json", { width: 1000, height: 960 });
  await app.press("id:nav-account");
  await app.press("id:account-uid-switcher-toggle");
  await app.type("game-uid", "1987654321");

  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("当前游戏 UID：1987654321");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("删除历史记录");
  await app.keyboard.press("tab");

  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
  expect(app.texts()).toContain("删除 UID 1987654321 的历史记录？");

  // The default focus is 取消: Enter cancels and restores focus to 删除历史记录.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  expect(app.texts()).not.toContain("已清除 UID 1987654321 的本机历史记录");

  // Enter reopens; two Tabs cycle back to 取消 and Enter cancels.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  expect(app.texts()).not.toContain("已清除 UID 1987654321 的本机历史记录");

  // Escape cancels without clearing.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  expect(app.texts()).not.toContain("已清除 UID 1987654321 的本机历史记录");

  // Tab moves to 确认删除; Enter clears the history.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("已清除 UID 1987654321 的本机历史记录");
});
