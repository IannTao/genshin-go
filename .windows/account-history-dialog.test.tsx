// Real Windows window keyboard contract for the TSX account page history
// deletion dialog in the production App entry.
import { expect, open, test } from "nsh/test";

test("production TSX account history dialog keeps the keyboard contract in a real Windows window", async () => {
  const app = await open("../App.tsx", { width: 1080, height: 1000 });
  await app.press("id:nav-account");
  await app.press("打开 UID 管理");
  await app.type("game-uid", "1987654321");

  // Reading order: input -> 创建 UID 数据空间 -> 资料管理 -> 删除历史记录.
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

  // The default focus is 取消: Enter cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  expect(app.texts()).not.toContain("已清除 UID 1987654321 的本机历史记录");

  // Enter reopens; two Tabs stay trapped and wrap back to 取消; Enter cancels.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  expect(app.texts()).not.toContain("已清除 UID 1987654321 的本机历史记录");

  // Escape cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(false);
  expect(app.texts()).not.toContain("已清除 UID 1987654321 的本机历史记录");

  // Tab moves from 取消 to the confirm action; Enter clears the history.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("已清除 UID 1987654321 的本机历史记录");
});
