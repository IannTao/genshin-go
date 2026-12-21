// Real Windows window keyboard contracts for the TSX account page removal and
// history deletion confirmation dialogs.
import { expect, open, test } from "nsh/test";

type TestApp = Awaited<ReturnType<typeof open>>;

async function verifyCancelAndTrap(
  app: TestApp,
  dialog: string,
  title: string,
  triggerStillVisible: () => void,
) {
  // The default focus is 取消: Enter cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(false);
  triggerStillVisible();

  // Enter reopens from the restored trigger focus.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(true);
  expect(app.texts()).toContain(title);

  // Two Tabs stay trapped between 取消 and the confirm action, wrapping back.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(false);
  triggerStillVisible();

  // Escape cancels and restores focus to the trigger.
  await app.keyboard.press("enter");
  expect(app.shows(dialog)).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows(dialog)).toBe(false);
  triggerStillVisible();
}

test("TSX account history deletion keeps the keyboard contract in a real Windows window", async () => {
  const app = await open("../AccountApp.tsx", { width: 1080, height: 1000 });
  await app.press("id:nav-account");
  await app.press("id:account-uid-switcher-toggle");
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

  await verifyCancelAndTrap(app, "id:profile-history-delete-dialog", "删除 UID 1987654321 的历史记录？", () => {
    expect(app.texts()).not.toContain("已清除 UID 1987654321 的本机历史记录");
  });

  // Tab moves from 取消 to the confirm action; Enter clears the history.
  await app.keyboard.press("enter");
  expect(app.shows("id:profile-history-delete-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("已清除 UID 1987654321 的本机历史记录");
});

test("TSX account removal keeps the keyboard contract in a real Windows window", async () => {
  const app = await open("../AccountApp.tsx", { width: 1080, height: 1000 });
  await app.press("id:nav-account");
  await app.press("扫码添加米哈游账号");
  await app.press("模拟扫码确认");
  await app.waitFor("米游社授权已保存");
  await app.press("管理授权");

  // Reading order after 管理授权: 检查授权 -> 移除账号 -> removal dialog.
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  expect(app.shows("id:account-removal-dialog")).toBe(true);
  expect(app.texts()).toContain("移除米哈游账号 10001？");

  await verifyCancelAndTrap(app, "id:account-removal-dialog", "移除米哈游账号 10001？", () => {
    expect(app.texts()).toContain("米哈游账号：10001");
  });

  // Tab moves from 取消 to the confirm action; Enter removes the account.
  await app.keyboard.press("enter");
  expect(app.shows("id:account-removal-dialog")).toBe(true);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("尚未保存米哈游账号");
  expect(app.texts()).toContain("已移除米游社授权，已保留 UID 数据");
});
